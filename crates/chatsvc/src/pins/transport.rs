use serde_json::{Value, json};
use session::trusted_url::redirect_may_carry_credentials;
use session::{ApiResponse, App, Request, Scope, Session};

use crate::error::{Error, Result};

pub const CSA_RESOURCE: &str = "https://chatsvcagg.teams.microsoft.com";
pub const CSA_SCOPE: &str = "user_impersonation";

pub trait CsaTransport {
    fn send(&self, request: Request) -> impl std::future::Future<Output = Result<ApiResponse>>;
}

pub struct SessionTransport {
    session: Session,
    scope: Scope,
}

impl SessionTransport {
    pub fn new(session: &Session) -> Self {
        SessionTransport::with_scope(session, Scope::new(CSA_RESOURCE, CSA_SCOPE))
    }

    pub fn with_scope(session: &Session, scope: Scope) -> Self {
        SessionTransport {
            session: session.clone(),
            scope,
        }
    }
}

fn is_commercial_front_host(host: &str) -> bool {
    matches!(
        host,
        "teams.cloud.microsoft"
            | "teams.cloud.microsoft.mcas.ms"
            | "teams.microsoft.com"
            | "teams.microsoft.com.mcas.ms"
    )
}

fn csa_url_diag(raw: &str) -> String {
    let Ok(parsed) = url::Url::parse(raw) else {
        return "invalid-url".to_owned();
    };
    let host = parsed.host_str().unwrap_or("unknown");
    let region = parsed
        .path()
        .to_ascii_lowercase()
        .strip_prefix("/api/csa/")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("none")
        .to_owned();
    format!("{host}/api/csa/{region}")
}

fn origin_host_diag(origin: Option<&str>) -> String {
    match origin {
        None => "none".to_owned(),
        Some(raw) => url::Url::parse(raw)
            .ok()
            .and_then(|parsed| parsed.host_str().map(str::to_owned))
            .unwrap_or_else(|| "invalid".to_owned()),
    }
}

fn should_fallback_to_default_csa(
    original_url: &str,
    rewritten_url: &str,
    authz_origin: Option<&str>,
) -> bool {
    if original_url == rewritten_url {
        return false;
    }
    if let Some(origin) = authz_origin {
        let Ok(parsed_origin) = url::Url::parse(origin) else {
            return false;
        };
        if parsed_origin.scheme() != "https"
            || !parsed_origin
                .host_str()
                .is_some_and(is_commercial_front_host)
            || parsed_origin.port().is_some()
        {
            return false;
        }
    }
    let Some(rest) = original_url.strip_prefix(crate::endpoints::DEFAULT_CSA) else {
        return false;
    };
    if !rest.is_empty() && !rest.starts_with(['/', '?']) {
        return false;
    }
    let Ok(parsed) = url::Url::parse(rewritten_url) else {
        return false;
    };
    if parsed.scheme() != "https"
        || !parsed.host_str().is_some_and(is_commercial_front_host)
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return false;
    }
    // Fail closed: only allow commercial `/api/csa/<region>/...` paths on commercial front hosts,
    // never crossing sovereign cloud regions (GCC, GCC High, DoD, China) back to commercial emea.
    let lower_path = parsed.path().to_ascii_lowercase();
    let Some(region) = lower_path
        .strip_prefix("/api/csa/")
        .and_then(|rest| rest.split('/').next())
    else {
        return false;
    };
    if region.is_empty()
        || !region
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return false;
    }
    if region.starts_with("gcc")
        || region.starts_with("usgov")
        || region.starts_with("dod")
        || matches!(region, "cn" | "china" | "gallatin" | "mooncake")
    {
        return false;
    }
    true
}

impl CsaTransport for SessionTransport {
    async fn send(&self, request: Request) -> Result<ApiResponse> {
        let endpoints = crate::endpoints::resolve(&self.session).await;
        let rewritten = endpoints.rewrite_request(request.clone());
        let rewritten_url = rewritten.url.clone();
        let fallback_allowed = should_fallback_to_default_csa(
            &request.url,
            &rewritten_url,
            endpoints.authz_origin.as_deref(),
        );
        let mut answers = self.session.batch(&[rewritten], &self.scope).await?;
        let answer = answers.remove(0);
        if answer.status == 404
            && request.url.starts_with(crate::endpoints::DEFAULT_CSA)
            && rewritten_url != request.url
        {
            if fallback_allowed {
                log::warn!(
                    "csa: {} returned 404, falling back to default CSA",
                    csa_url_diag(&rewritten_url)
                );
                let mut fallback = self.session.batch(&[request], &self.scope).await?;
                let fallback_answer = fallback.remove(0);
                if fallback_answer.status == 404 {
                    log::warn!("csa: fallback default CSA also returned 404");
                }
                return Ok(fallback_answer);
            }
            log::warn!(
                "csa: {} returned 404 (fallback skipped; origin={})",
                csa_url_diag(&rewritten_url),
                origin_host_diag(endpoints.authz_origin.as_deref())
            );
        }
        Ok(answer)
    }
}

const SKYPE_FETCH_BODY: &str = concat!(
    include_str!("../../assets/skype_token.js"),
    include_str!("../../assets/csa_skype_fetch.js")
);

/// Teams sends the skype token and the chat service endpoint next to the CSA bearer on the pinned post routes.
pub struct SkypeTokenTransport {
    session: Session,
    scope: Scope,
}

impl SkypeTokenTransport {
    pub fn new(session: &Session) -> Self {
        SkypeTokenTransport {
            session: session.clone(),
            scope: Scope::new(CSA_RESOURCE, CSA_SCOPE),
        }
    }
}

pub fn skype_fetch_args(request: &Request) -> Value {
    let mut headers: serde_json::Map<String, Value> = request
        .headers
        .iter()
        .map(|(name, value)| (name.clone(), Value::String(value.clone())))
        .collect();
    // Match session WireRequest: JSON bodies need Content-Type or MT returns 415.
    if request.body.is_some()
        && !headers
            .keys()
            .any(|name| name.eq_ignore_ascii_case("Content-Type"))
    {
        headers.insert(
            "Content-Type".into(),
            Value::String("application/json".into()),
        );
    }
    json!({
        "method": request.method.as_str(),
        "url": request.url,
        "headers": headers,
        "body": request.body,
    })
}

pub fn skype_fetch_answer(answer: Value) -> ApiResponse {
    ApiResponse {
        status: answer
            .get("status")
            .and_then(Value::as_u64)
            .and_then(|status| u16::try_from(status).ok())
            .unwrap_or(0),
        retry_after: answer
            .get("retryAfter")
            .and_then(Value::as_str)
            .map(str::to_owned),
        body: answer.get("body").cloned().unwrap_or(Value::Null),
    }
}

impl SkypeTokenTransport {
    async fn send_native(&self, request: &Request, authz_urls: &[String]) -> Result<ApiResponse> {
        for attempt in 0..2 {
            let (skype_token, chat_service) =
                crate::authz::skype_token(&self.session, authz_urls).await?;
            let mut prepared = request.clone();
            prepared
                .headers
                .retain(|(name, _)| !name.eq_ignore_ascii_case("x-skypetoken"));
            prepared
                .headers
                .push(("x-skypetoken".to_owned(), skype_token.clone()));
            if let Some(chat_service) = chat_service {
                prepared
                    .headers
                    .retain(|(name, _)| !name.eq_ignore_ascii_case("x-csendpoint"));
                prepared
                    .headers
                    .push(("x-csendpoint".to_owned(), chat_service));
            }
            // Both attempts attach the CSA bearer on an anonymous request. A 401 may be the
            // Skype token or the CSA bearer; Session must not treat the second rejection as a
            // shared CSA failure and reload tabs used by other work on this Session. The second
            // attempt replaces a CSA bearer the server revoked before it expired.
            let csa_token = self
                .session
                .access_token(App::Teams, &self.scope, attempt > 0)
                .await?;
            prepared
                .headers
                .retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
            prepared
                .headers
                .push(("Authorization".to_owned(), format!("Bearer {csa_token}")));
            prepared.anonymous = true;
            let answer = self
                .session
                .batch(&[prepared], &self.scope)
                .await?
                .remove(0);
            if answer.status == 401 {
                crate::authz::invalidate(&self.session, &skype_token).await;
                if attempt == 0 {
                    continue;
                }
            }
            return Ok(answer);
        }
        unreachable!("loop returns on attempt 1")
    }
    async fn send_once(
        &self,
        endpoints: &crate::endpoints::ServiceEndpoints,
        request: &Request,
    ) -> Result<ApiResponse> {
        if !redirect_may_carry_credentials(&request.url) {
            return Err(Error::UnexpectedAnswer(format!(
                "refusing skype token request to {}",
                request.url
            )));
        }
        if self.session.is_native()
            && let Some(authz_urls) = endpoints.authz_urls()
        {
            return self.send_native(request, &authz_urls).await;
        }
        let answer = self
            .session
            .run_with_token(
                App::Teams,
                &self.scope,
                SKYPE_FETCH_BODY,
                &skype_fetch_args(request),
                false,
                request.method != session::Method::Get,
            )
            .await?;
        Ok(skype_fetch_answer(answer))
    }
}

impl CsaTransport for SkypeTokenTransport {
    async fn send(&self, request: Request) -> Result<ApiResponse> {
        let endpoints = crate::endpoints::resolve(&self.session).await;
        let rewritten = endpoints.rewrite_request(request.clone());
        let rewritten_url = rewritten.url.clone();
        let fallback_allowed = should_fallback_to_default_csa(
            &request.url,
            &rewritten_url,
            endpoints.authz_origin.as_deref(),
        );
        let answer = self.send_once(&endpoints, &rewritten).await?;
        if answer.status == 404
            && request.url.starts_with(crate::endpoints::DEFAULT_CSA)
            && rewritten_url != request.url
        {
            if fallback_allowed {
                log::warn!(
                    "csa: {} returned 404, falling back to default CSA",
                    csa_url_diag(&rewritten_url)
                );
                let fallback_answer = self.send_once(&endpoints, &request).await?;
                if fallback_answer.status == 404 {
                    log::warn!("csa: fallback default CSA also returned 404");
                }
                return Ok(fallback_answer);
            }
            log::warn!(
                "csa: {} returned 404 (fallback skipped; origin={})",
                csa_url_diag(&rewritten_url),
                origin_host_diag(endpoints.authz_origin.as_deref())
            );
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use session::Method;

    use super::*;

    #[test]
    fn skype_fetch_args_carry_method_url_headers_and_body() {
        let mut request = Request::delete("https://csa/pin");
        request
            .headers
            .push(("x-ms-continuation".to_owned(), "next".to_owned()));
        assert_eq!(
            skype_fetch_args(&request),
            json!({
                "method": "DELETE",
                "url": "https://csa/pin",
                "headers": {"x-ms-continuation": "next"},
                "body": null,
            })
        );
        let post = Request {
            method: Method::Post,
            ..Request::get("https://csa/pin")
        };
        assert_eq!(skype_fetch_args(&post)["method"], "POST");
        let with_body = Request::with_body(Method::Post, "https://csa/pin", json!({"a": 1}));
        assert_eq!(
            skype_fetch_args(&with_body)["headers"]["Content-Type"],
            "application/json"
        );
    }

    #[test]
    fn page_answers_become_api_responses() {
        let answer = skype_fetch_answer(json!({"status": 204, "retryAfter": null, "body": null}));
        assert_eq!(answer.status, 204);
        assert!(answer.is_success());
        let failed = skype_fetch_answer(json!({"status": 0, "body": "authz_http_401"}));
        assert!(!failed.is_success());
        assert_eq!(failed.body, json!("authz_http_401"));
    }

    #[test]
    fn skype_token_requests_stay_on_the_chatsvc_host_family() {
        assert!(redirect_may_carry_credentials(
            "https://teams.cloud.microsoft/api/csa/emea/api/v1/teams/users/me"
        ));
        assert!(redirect_may_carry_credentials(
            "https://gov.teams.microsoft.us/api/csa/usgov/api/v1"
        ));
        assert!(!redirect_may_carry_credentials(
            "https://contoso.sharepoint.com/sites/team"
        ));
        assert!(!redirect_may_carry_credentials("https://outlook.live.com/"));
    }

    #[test]
    fn commercial_csa_fallback_is_restricted_to_rewritten_commercial_teams_cloud_urls() {
        let default_url =
            "https://teams.cloud.microsoft/api/csa/emea/api/v1/teams/users/me/conversationFolders";
        let commercial_origin = Some("https://teams.cloud.microsoft");
        // Rewritten commercial regional URL on teams.cloud.microsoft is eligible.
        assert!(should_fallback_to_default_csa(
            default_url,
            "https://teams.cloud.microsoft/api/csa/apac/api/v1/teams/users/me/conversationFolders",
            commercial_origin,
        ));
        assert!(should_fallback_to_default_csa(
            default_url,
            "https://teams.cloud.microsoft/api/csa/amer/api/v1/teams/users/me/conversationFolders",
            None,
        ));
        assert!(should_fallback_to_default_csa(
            default_url,
            "https://teams.cloud.microsoft/api/csa/apac/api/v1/teams/users/me/conversationFolders",
            Some("https://teams.microsoft.com"),
        ));
        assert!(should_fallback_to_default_csa(
            default_url,
            "https://teams.microsoft.com/api/csa/apac/api/v1/teams/users/me/conversationFolders",
            Some("https://teams.microsoft.com"),
        ));
        assert!(should_fallback_to_default_csa(
            default_url,
            "https://teams.cloud.microsoft.mcas.ms/api/csa/apac/api/v1/teams/users/me/conversationFolders",
            Some("https://teams.cloud.microsoft.mcas.ms"),
        ));
        // Unchanged URL does not retry.
        assert!(!should_fallback_to_default_csa(
            default_url,
            default_url,
            commercial_origin
        ));
        // Sovereign clouds, mixed-case/encoded paths, non-CSA paths, and sovereign authz origins
        // never fall back to commercial default.
        for (rewritten, origin) in [
            (
                "https://gov.teams.microsoft.us/api/csa/usgov/api/v1/teams/users/me/conversationFolders",
                Some("https://gov.teams.microsoft.us"),
            ),
            (
                "https://dod.teams.microsoft.us/api/csa/dod/api/v1/teams/users/me/conversationFolders",
                Some("https://dod.teams.microsoft.us"),
            ),
            (
                "https://teams.microsoft.com/api/csa/gcc/api/v1/teams/users/me/conversationFolders",
                Some("https://teams.microsoft.com"),
            ),
            (
                "https://teams.cloud.microsoft/api/csa/gcc/api/v1/teams/users/me/conversationFolders",
                commercial_origin,
            ),
            (
                "https://teams.cloud.microsoft/API/CSA/gcc-high/api/v1/teams/users/me/conversationFolders",
                commercial_origin,
            ),
            (
                "https://teams.cloud.microsoft/api/csa/usgov-dod/api/v1/teams/users/me/conversationFolders",
                commercial_origin,
            ),
            (
                "https://teams.cloud.microsoft/api/csa/%67cc/api/v1/teams/users/me/conversationFolders",
                commercial_origin,
            ),
            (
                "https://teams.cloud.microsoft/api/other/apac/api/v1/teams/users/me/conversationFolders",
                commercial_origin,
            ),
            (
                "https://teams.cloud.microsoft/api/csa/apac/api/v1/teams/users/me/conversationFolders",
                Some("https://gov.teams.microsoft.us"),
            ),
        ] {
            assert!(
                !should_fallback_to_default_csa(default_url, rewritten, origin),
                "expected fallback disabled for ({rewritten}, {origin:?})"
            );
        }
        // Non-CSA original URLs are never eligible.
        assert!(!should_fallback_to_default_csa(
            "https://teams.cloud.microsoft/api/mt/emea/beta/users/tenants",
            "https://teams.cloud.microsoft/api/mt/part/apac-01/beta/users/tenants",
            commercial_origin,
        ));
        assert!(!should_fallback_to_default_csa(
            "https://teams.cloud.microsoft/api/nss/emea/v1/me/notificationSettings",
            "https://teams.cloud.microsoft/api/nss/apac/v1/me/notificationSettings",
            commercial_origin,
        ));
    }
}
