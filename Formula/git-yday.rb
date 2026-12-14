class GitYday < Formula
  desc "Generate standup reports across local Git repositories in parallel"
  homepage "https://github.com/wonderg/git-yday"
  version "1.0.0"

  on_macos do
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-macos-arm64", using: :nounzip
    sha256 "5bf67fedae5b5a3c37913f9285972b7dffe81341370b3cc7c4aacc3d370107ab"

    depends_on arch: :arm64
  end

  on_linux do
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-linux-x86_64", using: :nounzip
    sha256 "12b7c5aedc39c2696ec5917033836ac7185f3deb5c79288128979ffbd1e74b6c"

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
  end
end
