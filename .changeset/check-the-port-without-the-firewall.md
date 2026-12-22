---
krp-script-hook-server: patch
---

# No firewall question about `krp-server.exe`

The launcher no longer opens the server's port to the network to check whether it is free, so Windows' firewall doesn't ask about it. A port that another program uses only on the same PC now counts as taken.
