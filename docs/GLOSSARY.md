# Glossary

**Unpacked executable**:
`kart.exe.unpacked.exe`, the copy of the game's `kart.exe` that Steamless has stripped of Steam's DRM wrapper (SteamStub), so its code is readable on disk. Used only for research; the game itself keeps running from `kart.exe`.
_Avoid_: dump, decrypted exe, unpacked exe

**Engine**:
PiBoSo's engine inside `kart.exe`: window, main loop, rendering, input, physics, and plugin loading.

**Game module**:
Kart Racing Pro's own game logic inside `kart.exe` (sessions, karts, UI), linked into the same image as the engine and talking to it only through the engine dispatcher and game events.
_Avoid_: game logic, mod

**Engine dispatcher**:
The engine function the game module calls for everything it needs from the engine, with an id that selects the engine call and that call's arguments.
_Avoid_: dispatcher, syscall table
