<div align="center">

# unjar 🍪

**Your browser's cookies, ready for curl, yt-dlp and scripts**

[<img src="https://badges.ws/crates/v/unjar" alt="version" />](https://crates.io/crates/unjar)
[<img src="https://badges.ws/crates/docs/unjar" alt="docs" />](https://docs.rs/unjar)
[<img src="https://badges.ws/github/license/vladkens/unjar" alt="license" />](https://github.com/vladkens/unjar/blob/main/LICENSE)
[<img src="https://badges.ws/badge/follow-@uid127-black" alt="follow @uid127" />](https://x.com/uid127)

</div>

unjar gives curl, yt-dlp and your scripts the session you already have in your browser. Log in once as usual, and it exports the site's cookies as a `cookies.txt` file, JSON or a `Cookie:` header. No browser extension, no cookies copied by hand.

```sh
brew install vladkens/tap/unjar
unjar gitlab.com | curl -b - https://gitlab.com/api/v4/user    # as the user you're logged in as
```

## 🌟 Features

- 🌐 **Ten browsers**: Chrome, Edge, Brave, Firefox, Safari, Helium and [others](#-supported-browsers)
- 🔓 **Decrypts Chromium's cookies** by the key in the Keychain, GNOME Keyring, KWallet or Windows
- 🧭 Reads your default browser unless told otherwise
- 🎯 Another profile by its ID, name, a unique part of it, or a path
- 📄 `cookies.txt` for curl, wget and yt-dlp, JSON, or a `Cookie:` header
- 🧩 One domain, several, or every cookie of the profile
- 🏷️ The browser's version, for a User-Agent that matches the cookies
- 🦀 **A Rust library** without the command line's dependencies

Requires macOS, Linux or Windows.

## 📥 Installation

Install with [Homebrew](https://brew.sh/):

```sh
brew install vladkens/tap/unjar
```

With Rust:

```sh
cargo install unjar
```

Or download the binary for macOS (Apple silicon), Linux or Windows from the [latest release](https://github.com/vladkens/unjar/releases/latest) and put it into a folder on your `PATH`.

<details>
<summary>Build from the sources</summary>

```sh
git clone https://github.com/vladkens/unjar && cd unjar
make build && cp target/release/unjar ~/.local/bin/
```

</details>

## 🚀 Usage

```sh
unjar list                     # the browser profiles on this machine
unjar info                     # the profile it reads, with the browser's version
unjar x.com                    # x.com's cookies from your default browser, as cookies.txt
unjar x.com t.co               # several domains; all: every cookie of the profile
unjar -b firefox x.com         # from another browser
unjar -p Work x.com            # from another profile, by its ID, name or path
unjar -f json x.com            # as JSON
unjar -f header x.com          # as a Cookie: header value, for one domain
unjar -o cookies.txt x.com     # into a file
```

`unjar --help` has each option's details. On Linux, and where your default browser isn't supported, unjar reads Chrome.

### Recipes

A video only your account can watch, with [yt-dlp](https://github.com/yt-dlp/yt-dlp):

```sh
unjar -o cookies.txt youtube.com && yt-dlp --cookies cookies.txt <url>
```

An X account for [twscrape](https://github.com/vladkens/twscrape), under the name `my_account`:

```sh
unjar -f header x.com | twscrape add_cookie my_account
```

## 🌐 Supported browsers

✅ tested · 🟡 implemented, not yet tested · 🚧 not implemented

| Browser  | macOS | Linux | Windows |
| -------- | :---: | :---: | :-----: |
| Chrome   |  ✅   |  🟡   |   🚧    |
| Chromium |  🟡   |  🟡   |   🟡    |
| Edge     |  ✅   |  🟡   |   🚧    |
| Brave    |  🟡   |  ✅   |   🟡    |
| Vivaldi  |  🟡   |  ✅   |   🟡    |
| Opera    |  🟡   |  🟡   |   🟡    |
| Arc      |  🟡   |   —   |   🚧    |
| Helium   |  ✅   |  🟡   |   ✅    |
| Firefox  |  ✅   |  🟡   |   ✅    |
| Safari   |  ✅   |   —   |    —    |

- **macOS** asks you to allow access to the browser's key in your Keychain.
- **Linux** asks you to unlock GNOME Keyring or KWallet, if it's locked.
- **Windows** lets only Chrome and Edge themselves decrypt their cookies, and unjar doesn't work around that. Close other Chromium-based browsers first: they lock their cookies while they run.

## 📚 Library

```sh
cargo add unjar --no-default-features
```

```rust
use unjar::Browser;

let profile = Browser::Chrome.find_profile("Default")?;
let jar = profile.cookies()?.domain("x.com");

for c in jar.iter() {
  println!("{}={}", c.name, c.value);
}

let header = jar.to_header(); // or hand them straight to an HTTP client
```

`--no-default-features` leaves out the command line. The API is on [docs.rs](https://docs.rs/unjar).

## 🤝 Contributing

Pull requests are welcome, including ones made with agents: point yours at [AGENTS.md](AGENTS.md).

## 📝 License

Distributed under the [MIT License](LICENSE).
