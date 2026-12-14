class GitYday < Formula
  desc "Generate standup reports across local Git repositories in parallel"
  homepage "https://github.com/wonderg/git-yday"
  version "1.0.0"

  on_macos do
    depends_on arch: :arm64
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-macos-arm64", using: :nounzip
    sha256 "5bf67fedae5b5a3c37913f9285972b7dffe81341370b3cc7c4aacc3d370107ab"
  end
  on_linux do
    depends_on arch: :x86_64
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-linux-x86_64", using: :nounzip
    sha256 "12b7c5aedc39c2696ec5917033836ac7185f3deb5c79288128979ffbd1e74b6c"
  end

  depends_on "git"
  def install
    bin.install Dir["git-yday-*"].first => "git-yday"
    generate_completions_from_executable(bin/"git-yday", "--completions", shells: [:bash, :zsh, :fish])
  end

  test do
    system "git", "init", "--quiet"
    assert_equal "[]", shell_output("#{bin}/git-yday --no-config -a all --format json").strip
  end
end
