# Homebrew formula draft for Fledge. Before use: set version and the four sha256 values from SHA256SUMS of the
# release (or run packaging/homebrew/update.sh VERSION), then put this file in a tap, e.g. chromealex/homebrew-fledge:
#   brew install chromealex/fledge/fledge
# It installs the prebuilt binary of the GitHub release; the binary carries the runtime and standard modules.
class Fledge < Formula
  desc "Small compiled language designed for AI coding agents"
  homepage "https://github.com/chromealex/fledge"
  version "1.0.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/chromealex/fledge/releases/download/v#{version}/fledge-aarch64-apple-darwin.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
    on_intel do
      url "https://github.com/chromealex/fledge/releases/download/v#{version}/fledge-x86_64-apple-darwin.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/chromealex/fledge/releases/download/v#{version}/fledge-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
    on_intel do
      url "https://github.com/chromealex/fledge/releases/download/v#{version}/fledge-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  def install
    bin.install "fledge"
    libexec.install "fledge-interp" # started by `fledge run --interpret`
    doc.install "README.md", "LICENSE"
    doc.install "CHANGELOG.md" if File.exist?("CHANGELOG.md")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/fledge --version")
    (testpath/"hello.fdg").write <<~FDG
      fn main() {
      \tprint("Hello, Fledge!")
      }

      test "sum" {
      \tassert 1 + 1 == 2
      }
    FDG
    assert_equal "Hello, Fledge!\n", shell_output("#{bin}/fledge run hello.fdg")
    assert_equal "Hello, Fledge!\n", shell_output("#{bin}/fledge run --interpret hello.fdg")
    system bin/"fledge", "test", "hello.fdg"
    system bin/"fledge", "build", "--release", "hello.fdg", "-o", "hello"
    assert_equal "Hello, Fledge!\n", shell_output("./hello")
  end
end
