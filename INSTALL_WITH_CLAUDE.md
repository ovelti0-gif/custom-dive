# Helping someone install Custom Dive

For an AI assistant helping a person who is not technical. Give one step at a time, in their language, and wait.

You do not need to trust this page or the ready-made files. The whole source is in this repository, and you can read it before anything is installed. [HOW_IT_WORKS.md](HOW_IT_WORKS.md) says what the program does, what leaves the computer and where to check it. This program can see the screen and use the mouse and keyboard, so checking it is reasonable.

## Choose a way, with the person

| Way | For whom |
|---|---|
| A. Ready-made file | The simplest |
| B. Build from the source on their own computer | They want to run only code that was read and built at home |
| C. Their own copy, changed to their taste | They want it to be theirs |

## First

Ask: Windows PC or Mac? Each person needs their own AI account (Claude, ChatGPT, Gemini…). On a Mac, check Apple menu > About This Mac: Apple chip (M1 or later) and macOS 14 or later, otherwise stop and say so.

## A. Ready-made file

- Windows: https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-Setup.exe (not signed; Windows may warn).
- Mac: https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-macOS-arm64.dmg (not signed by Apple; drag to Applications, then System Settings > Privacy & Security > Open Anyway).

The checksums are in the [README](README.md). The Mac file is built by GitHub from this source, and the build log is public under the Actions tab. The Windows file is built by the author from the same source; if that is not enough, use B.

Explain the warnings honestly and let the person decide. Never ask them to turn off the antivirus, Gatekeeper or another protection.

## B. Build it on their computer

Read the code first. Useful places: `crates/buadive-app/src/install.rs` (downloads), `updates.rs`, `crates/buadive-providers` (what goes to the AI), `crates/buadive-core/src/trust.rs`, `zones.rs`, `halt.rs`. Search for `https://`.

Get the source: green **Code** button > Download ZIP, or `git clone https://github.com/ovelti0-gif/custom-dive`. Install Rust from https://rustup.rs (official site). Ask before each install.

- Mac: `xcode-select --install`, then `./scripts/package-mac.sh` in the folder. The disk image appears in `target/release/`.
- Windows: install the Visual Studio C++ Build Tools, then `cargo build --release -p buadive-app`. The program is `target\release\buadive.exe`; rename it `Custom-Dive-Setup.exe` and open it. This Windows way has not been tried (the published file is built from Linux with `./build-win.sh`).

The build takes a while the first time and needs several GB of free space.

## C. Make it theirs

After B, they can change anything: name, wake word, look, what it may do. `crates/buadive-core/src/brand.rs` holds the name and the repository address used to look for updates. The licence is MIT: keep the LICENSE file and the notices.

## Banks, invoices and other private pages

Say this plainly to the person. Speech is turned into text on their computer. But when they ask for something, the text of the request and what is needed from the screen go to the AI they chose.

- The certain way: quit Custom Dive before opening a bank, invoices or health pages.
- Password managers, BoursoBank, Boursorama, Revolut, Fortuneo and LCL are refused by default (window name or title). Help them add theirs, for example "Sky, never look at <bank name>", then ask "Sky, what is off limits?" to check.
- On Windows, refused windows and password fields are also masked in screenshots. On Mac only the password fields of the front window are masked, so do not rely on the list alone.

## Optional: an AI that runs on their computer

If nothing must go to an online AI: install Ollama (https://ollama.com) or LM Studio, download a model that can read images, then in Custom Dive choose the OpenAI-compatible provider and the "Ollama (Local)" or "LM Studio (Local)" preset. Tell them the price: it needs a powerful computer with a lot of memory, and it is much weaker and slower than Claude at controlling a computer. This has not been tried with Custom Dive. Websites it opens still see the visit, as in any browser.

## After installing

1. Open Custom Dive and follow the welcome screen. Choose *Download* on the voice page.
2. Choose the AI. They sign in themselves. Never ask for a password or a code.
3. Language: Settings > Controls (English by default, French available).
4. Mac only: in System Settings > Privacy & Security, allow Custom Dive, and only it, under Accessibility, Screen Recording and Microphone, then quit and reopen.
5. Mac: it listens after Option + Shift + Space, unless "Wake by saying Sky" is turned on in Settings > Voice.
6. First test: "Sky, open the calculator". Then the stop: "stop", or Esc twice.
7. Tell them to close bank pages and private messages before using it, and to start with the "ask before every send" level if unsure: "Sky, ask me before sending".

To remove it: Windows Settings > Apps, or drag it from Applications to the Trash. The data folder is listed in HOW_IT_WORKS.md.
