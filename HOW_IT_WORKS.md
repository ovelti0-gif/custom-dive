# How Custom Dive works, from A to Z

Written for a person, or their AI assistant, who wants to understand the program before running it. Do not take this page on trust: every point names where to check it in the code.

## In one paragraph

Custom Dive is a desktop program written in Rust. You talk; your speech is turned into text on your own computer; the request goes to the AI you chose, with your own account; the AI asks the program to look at the screen, click or type; the program does it and shows the answer. There is no Custom Dive server and no Custom Dive account.

## The path of one request

1. **Microphone.** A small voice detector notices that someone is speaking (`crates/buadive-voice`).
2. **Speech to text, on your computer.** A speech model downloaded once does the transcription. The audio is not sent to the AI.
3. **Wake word.** Say "Sky", then your request.
4. **Local shortcuts.** Common things (stop, volume, opening an app…) are recognised without any AI (`crates/buadive-core/src/english.rs`, `french.rs`, `daily/`).
5. **Your AI.** Everything else goes to the provider you picked: Claude through Claude Code, ChatGPT through Codex, Gemini, and others, or your own API key (`crates/buadive-providers`).
6. **Actions.** The AI answers with tool calls. The program reads windows through the system's accessibility interface, takes screenshots when needed, and moves the mouse and keyboard (`crates/buadive-agent`, `buadive-uia`, `buadive-cursor`).
7. **Checks.** Before each action, the program itself checks the stop gate (`core/src/halt.rs`), your forbidden apps and folders (`core/src/zones.rs`) and what you allowed it to do alone (`core/src/trust.rs`).

## What leaves the computer

| What | Where | When |
|---|---|---|
| Your request as text, and the screen content or screenshots the task needs | The AI provider you chose, under its terms | While it handles a request |
| Web requests | The sites it opens or reads for you | When the task needs the web |
| Downloads of the speech model and voice libraries, with fixed checksums | Hugging Face, PyPI, GitHub (`crates/buadive-app/src/install.rs`) | At setup, or if you pick another model |
| Installing your AI's official tool | Its publisher | Only if you ask for it at setup |
| A read of `version.json` | This GitHub repository (`crates/buadive-app/src/updates.rs`) | Only when you click to check for updates |
| The sentence you just said, as text | TypeSafe (`crates/buadive-providers/src/jev.rs`) | Only if you add a TypeSafe key yourself. Off otherwise |

The code contains no telemetry and no server belonging to the authors. The authors receive nothing: not your voice, screen, history, passwords or tokens. What your AI provider receives is governed by your account with it, so "fully local" does not apply to the AI's thinking.

To check this yourself: search the code for `https://` and for `reqwest`.

## What stays on the computer

Settings, notes it remembers, the action history and technical logs: `%APPDATA%\BUADive-Computer` on Windows, `~/Library/Application Support/BUADive-Computer` on Mac. API keys you type are kept in Windows Credential Manager or the macOS Keychain. Signing in to a subscription is done by the provider's own tool; Custom Dive does not see your password. Delete the folder to erase the data. (The folder keeps the name of the project it started from.)

## What it is allowed to do

- **Default level:** it acts on its own, but asks the first time before sending something in an app.
- You can choose "ask before every send" or full autonomy, by voice or in the settings.
- At every level it asks before paying, permanently deleting, dealing with passwords or accepting a contract.
- Only your words change these rules: a web page or a received message cannot.
- Replying to messages in your place is off until you allow it, person by person or app by app.
- You can forbid apps and folders.

## Stopping it

Say "stop", or press **Esc** twice. It freezes, keeps what it was doing, and answers "what were you doing?". Say "resume" to continue.

## Changing it

Almost everything is a setting, and you can ask by voice: language, AI and model, autonomy, how the answers look, where the small indicator sits or whether it is hidden. To change more, the whole source is here under the MIT licence: copy it, edit it, build your own. The name and the repository address are in `crates/buadive-core/src/brand.rs`.

## What has and has not been tested

Automated tests pass on the development machine. Version 6 has not yet had real use: the voice stop, autonomy levels, background watching, replies and new styles are new. The Mac app builds, but nobody has tried it by hand yet. Background watching, answer styles and copy history are Windows only.

## Credits

Built on open-source work; see [LICENSE](LICENSE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
