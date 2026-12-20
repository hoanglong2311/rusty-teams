cask "rusty-teams" do
  version "0.11.2"
  sha256 "4549afa711eacf540ac6ecb30a9af06f0640cd70c184844f5b3b12d8272ceef2"

  url "https://github.com/hoanglong2311/rusty-teams/releases/download/v#{version}/rusty-teams-#{version}-macos-arm64.zip"
  name "Rusty Teams"
  desc "Native Microsoft Teams chat client (community fork)"
  homepage "https://github.com/hoanglong2311/rusty-teams"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "Rusty Teams.app"

  postflight_steps do
    run "/usr/bin/xattr",
        args:         ["-dr", "com.apple.quarantine", "{{appdir}}/Rusty Teams.app"],
        must_succeed: false
  end

  uninstall quit: [
    "app.rusty-teams.teams",
    "org.rusty-teams.teams",
  ]

  zap trash: [
        "~/.rusty-teams/answer",
        "~/Library/Application Support/autostart/rusty-teams*.desktop",
        "~/Library/Application Support/ms-teams-linux*",
        "~/Library/Application Support/rusty-teams-*",
        "~/Library/Application Support/RustyTeams*",
        "~/Library/Caches/ms-teams-linux*",
        "~/Library/Caches/RustyTeams*",
        "~/Library/LaunchAgents/app.rusty-teams.teams*.plist",
        "~/Library/Preferences/app.rusty-teams.teams.plist",
        "~/Library/Preferences/org.rusty-teams.teams.plist",
      ],
      rmdir: [
        "~/.rusty-teams",
        "~/Library/Application Support/autostart",
      ]
end
