# Keep the DLLs of stopped scripts loaded

The hook never unloads a script's DLL, not even after a crash: it stays in memory until the game closes. A thread that a script left behind would crash the game if its code went away, and after a crash nothing in the script is in a known state.
