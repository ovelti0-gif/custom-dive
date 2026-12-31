# Helping someone install Custom Dive

For an AI assistant guiding a person who is not technical. Give one step at a time, in the person's language, and wait for them.

1. Check they have a Windows 10 or 11 PC (64-bit) and their own AI account (Claude, ChatGPT, Gemini…). Each person uses their own account.
2. Ask them to download **Custom-Dive-Setup.exe** from https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-Setup.exe
3. Optional check in PowerShell: `Get-FileHash "$env:USERPROFILE\Downloads\Custom-Dive-Setup.exe"`. Expected SHA-256: `fd1b629edca50ee8b0e532c6030e23777ae4a975109bc9a37cbc2d6c6f941c77`. If it differs, stop and delete the file.
4. They open the file. The app is not signed, so Windows may warn. Explain it honestly and let them decide. Never ask them to turn off the antivirus. If the antivirus blocks the file, stop there.
5. They open **Custom Dive** from the desktop, install the voice, then choose their AI in the settings and sign in themselves. Never ask for a password or a code.
6. First test: "Sky, open the calculator". "Stop" or Esc stops it.
7. Remind them to close bank pages and private messages before using it.

To remove it: Windows Settings > Apps.
