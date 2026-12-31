# Helping someone install Custom Dive

For an AI assistant guiding a person who is not technical. Give one step at a time, in the person's language, and wait for them.

First ask whether they have a Windows PC or a Mac.

## Windows

1. Check they have a Windows 10 or 11 PC (64-bit) and their own AI account (Claude, ChatGPT, Gemini…). Each person uses their own account.
2. Ask them to download **Custom-Dive-Setup.exe** from https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-Setup.exe
3. Optional check in PowerShell: `Get-FileHash "$env:USERPROFILE\Downloads\Custom-Dive-Setup.exe"`. Expected SHA-256: `fd1b629edca50ee8b0e532c6030e23777ae4a975109bc9a37cbc2d6c6f941c77`. If it differs, stop and delete the file.
4. They open the file. The app is not signed, so Windows may warn. Explain it honestly and let them decide. Never ask them to turn off the antivirus. If the antivirus blocks the file, stop there.
5. They open **Custom Dive** from the desktop, install the voice, then choose their AI in the settings and sign in themselves. Never ask for a password or a code.
6. First test: "Sky, open the calculator". "Stop" or Esc stops it.
7. Remind them to close bank pages and private messages before using it.

To remove it: Windows Settings > Apps.

## Mac (test version)

1. Apple menu > About This Mac: it needs an Apple chip (M1 or later) and macOS 14 or later. Otherwise stop there and say so.
2. Download https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-macOS-arm64.dmg
3. Optional check in Terminal: `shasum -a 256 ~/Downloads/Custom-Dive-macOS-arm64.dmg`. Expected: `7c65c861cb99610c22d4db75ed1495b06ea8404379b3a88eff384e0320e545db`. If it differs, stop and delete the file.
4. Open it and drag **Custom Dive** into Applications, then open the app. It is not signed by Apple, so macOS blocks it. Explain this honestly and let them decide: System Settings > Privacy & Security > Open Anyway. Never turn off Gatekeeper or another protection.
5. In Privacy & Security, they allow Custom Dive, and only it, under Accessibility, Screen Recording and Microphone, then quit and reopen it.
6. Install the voice, choose the language (Settings > Controls) and the AI. They sign in themselves. Never ask for a password or a code.
7. Same first test and same reminder as on Windows.

If the file does not work, the app can be built from this repository with `./scripts/package-mac.sh` (Xcode Command Line Tools and Rust needed). To remove it: drag it from Applications to the Trash.
