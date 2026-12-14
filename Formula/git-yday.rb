class GitYday < Formula
  desc "Generate standup reports across local Git repositories in parallel"
  homepage "https://github.com/wonderg/git-yday"
  version "1.1.0"

  on_macos do
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-macos-arm64", using: :nounzip
    sha256 "8e2f1aaf204bb56225ea111d44001964598a73c83e5b7a27b62a2d9d42f895f9"

    depends_on arch: :arm64
  end

  on_linux do
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-linux-x86_64", using: :nounzip
    sha256 "5918eb3dd521a9dfc117a59ce18f28b05b294d83c6e3643f51608dbfd8f5e87d"

    depends_on arch: :x86_64
  end

  uses_from_macos "git"

  def install
    bin.install Dir["git-yday-*"].fetch(0) => "git-yday"
    (bin/"git-yday").chmod 0755
    generate_completions_from_executable(bin/"git-yday", "--completions")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/git-yday --version")
    system "git", "init", "--quiet"
    system "git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
           "commit", "--allow-empty", "-qm", "Homebrew test commit"
    ENV.prepend_path "PATH", bin
    assert_match "Homebrew test commit", shell_output("git yday --no-config -a all -d 1")
    assert_match "Homebrew test commit", shell_output("git yday summarize --no-config --preview --provider codex -a all -d 1")
  end
end
