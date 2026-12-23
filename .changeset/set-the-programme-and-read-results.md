---
krp-script-hook-sdk: minor
krp-script-hook-server: minor
---

# Set the programme of an event and read all its results from server scripts

`restart_event` also changes the event's name, the lengths of its sessions, the kind of start and the rules, such as no driving aids. `event_settings` reads them.

`standings_of` and `laps_of` give the results of an earlier session of the event, such as the qualifying during the race. `starting_grid` and `penalties` tell about the race that runs. `setup` gives the setup of a driver's kart without the driver's notes, and `Event::SetupChanged` tells when it changes. A `Driver` also has the short name and the categories of the kart.

Server scripts built with an older version of the SDK have to be built again. Scripts for players stay as they are.
