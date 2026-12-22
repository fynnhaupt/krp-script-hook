---
name: research
description: Research how Kart Racing Pro works inside, from its unpacked executable and with runtime checks in the running game. Asks what to research, prepares REA, IDA and the probe, and writes the findings to docs/research/. Use when the user wants something about the game found out, or when other work needs a fact about the game that docs/research/ doesn't have.
argument-hint: "[question]"
---

# Research

Answer one **question** about the game with evidence, and leave the answer in `docs/research/`. Research ends at the findings: don't build hook or SDK features here.

Ask the user every question through your harness's interactive question tool when it has one (e.g. `AskUserQuestion` in Claude Code), with the likely replies as options. Only without such a tool, type the question as text.

## Steps

### 1. Settle the question

Read `docs/GLOSSARY.md`, and the headings and `## Unknowns` sections of every file in `docs/research/`.

If the user hasn't said what to research, ask: "What should I research?" Offer up to three open unknowns from those sections, the most useful for the hook first; the user can always type their own. If the question is too vague to tell when it is answered, ask what they want to do with the answer.

Read the files on the topic in full. If they already answer the question, show the answer and ask whether to go deeper.

Done when you can say in one sentence what would answer the question, and know what is already found.

### 2. Prepare

Read `docs/conventions/research.md` and follow it throughout; it holds the rules for the executable, the runtime checks and the findings. Then prepare both sides. They don't depend on each other, so run them at the same time.

**Reading the executable**

1. Load the `reverse-engineer-anything` skill.
2. Find the game and check the unpacked executable:

   ```powershell
   $steam = Split-Path (Get-ItemProperty 'HKCU:\Software\Valve\Steam').SteamExe
   $game = Select-String "$steam\steamapps\libraryfolders.vdf" -Pattern '"path"\s+"(.+)"' |
       ForEach-Object { "$($_.Matches[0].Groups[1].Value -replace '\\\\', '\')\steamapps\common\Kart Racing Pro" } |
       Where-Object { Test-Path "$_\kart.exe" } | Select-Object -First 1
   Get-Item "$game\kart.exe*" | Select-Object FullName, LastWriteTime
   (Get-FileHash "$game\kart.exe.unpacked.exe").Hash
   ```

   - It is missing, or older than `kart.exe`: the game may have been updated. Make a new one as the conventions say, or ask the user to if you can't run Steamless. Look at the old one and its IDA database first, and ask before replacing them: the database can hold names and comments.
   - Its hash differs from the one at the top of the topic's file: the addresses there no longer hold. Tell the user, and find them again before relying on them.
3. Open it through REA with IDA as the provider. REA analyses a temporary copy, so names and comments from the user's own IDA database are missing there. If REA can't open it, use the ida-mcp plugin on the user's database, and say so in one line; if that database is open in the user's IDA, leave it open.
4. Decompile one function that `docs/research/` names, and check that it matches. Addresses there are offsets: add the image base `0x140000000`.

**Runtime checks**

1. Read the help at the top of `crates/probe/probe.ps1` and the commands in `crates/probe/src/command.rs`.
2. If `Documents\PiBoSo\Kart Racing Pro\mods\tracks\krptest` is missing, run `crates\probe\probe.ps1 track`.
3. Build the probe: `cargo build --release -p krp-script-hook-probe`.

Don't start the game yet: while it runs, the probe can't be changed.

Done when a known function decompiles, the probe builds and the test track is installed. If one side can't be prepared, tell the user what is missing and go on with what the other side can answer.

### 3. Find the answer

Start from the addresses `docs/research/` already has and follow references from there. Keep apart what you read in the code, what you **inferred**, and what you **observed** in the running game.

Done when the code answers the question, or you can name what it can't tell.

### 4. Check it in the game

Do a runtime check for every claim the hook would rely on and the running game can show. Say beforehand what you expect to see if the claim is true, and what if it is false.

```powershell
crates\probe\probe.ps1 start -Track krptest -Minimized
crates\probe\probe.ps1 send 'steer 0' 'throttle 0' 'start'
crates\probe\probe.ps1 send 'state'
crates\probe\probe.ps1 stop
```

Leave out `-Minimized` when you need screenshots. If the probe lacks a command, stop the game and extend the probe. Keep the new command only if later checks will need it too; otherwise take it out again.

Stop every game you started, also when a check fails.

Done when every such claim is observed, refuted, or listed as an unknown with the reason, and no game you started is running.

### 5. Write the findings

Write them into the topic's file in `docs/research/`, in the style of the files there: mark inferred and observed claims, describe the method and date of a runtime check, and keep `## Unknowns` current, also in other files whose unknowns you settled. Correct an older finding that turned out wrong in place. Record a new term with the `documenting` skill.

Close the executable in REA (`close_binary`). If you changed the probe, run the project's checks from `AGENTS.md`.

Then tell the user the answer first, how sure it is, what stays unknown, and which files changed. Don't commit unless asked.

Done when someone could use the answer from the file alone, without this conversation.
