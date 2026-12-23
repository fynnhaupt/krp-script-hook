---
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Polls and admins for server scripts

`Context::start_poll` asks all players a question with up to 8 answers. They vote with `/vote 1` in the chat, read the result there, and the script gets it as `Event::PollEnded`. Each player has one vote and can change it, and who leaves takes it along.

`Event::GamePollStarted` and `Event::GamePollEnded` tell of the game's own polls, such as one to kick somebody, and `Context::stop_game_poll` stops one.

`Context::is_admin` and `Context::set_admin` read, give and take the rights of an admin, and `Event::AdminOrder` tells what admins order. Be careful with it: an admin can start the event again while others drive, which crashes their games, and no script can prevent that.

`/vote` belongs to krp-server now, so a script can't register it. Once a script has held a poll, text that starts with `/` no longer comes as `Event::Chat`, as while a script has commands.

Server scripts built with an older version of the SDK have to be built again.
