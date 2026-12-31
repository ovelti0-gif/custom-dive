# Helping someone install Custom Dive

For an AI assistant guiding a person who is not technical. Give one step at a time, in the person's language, and wait for them.

1. Check they have a Windows 10 or 11 PC (64-bit) and their own AI account (Claude, ChatGPT, Gemini…). Each person uses their own account.
2. Ask them to download **BUA-Dive-Setup.exe** from https://github.com/ovelti0-gif/custom-dive/raw/main/BUA-Dive-Setup.exe
3. Optional check in PowerShell: `Get-FileHash "$env:USERPROFILE\Downloads\BUA-Dive-Setup.exe"`. Expected SHA-256: `b6daa2089037279cf8b249552b9bb128f814558401def026dfd6cf9dfb6b98b1`. If it differs, stop and delete the file.
4. They open the file. The app is not signed, so Windows may warn. Explain it honestly and let them decide. Never ask them to turn off the antivirus. If the antivirus blocks the file, stop there.
5. They open **Sky** from the desktop, install the voice, then choose their AI in the settings and sign in themselves. Never ask for a password or a code.
6. First test: "Sky, open the calculator". "Stop" or Esc stops it.
7. Remind them to close bank pages and private messages before using it.

To remove it: Windows Settings > Apps.
