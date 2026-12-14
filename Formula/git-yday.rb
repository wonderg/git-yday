class GitYday < Formula
  desc "Generate standup reports across local Git repositories in parallel"
  homepage "https://github.com/wonderg/git-yday"
  version "0.4.0"

  on_macos do
    depends_on arch: :arm64
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-macos-arm64", using: :nounzip
    sha256 "42d3af5895b89b79ef1a67830399812c7335965aec0ea828746170a9279bd4fd"
  end
  on_linux do
    depends_on arch: :x86_64
    url "https://github.com/wonderg/git-yday/releases/download/v#{version}/git-yday-linux-x86_64", using: :nounzip
    sha256 "efb9d8956b1769ff4103b4f17ffca77433f2a02a5009d39717024bc706e22d86"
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
