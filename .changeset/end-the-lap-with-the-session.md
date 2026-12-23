---
krp-script-hook: patch
---

# No negative lap times after a session of a script

When a session that a script had started ended during a lap, the test session went on with that lap: `Event::Split` and `Event::Lap` told of negative times. The lap now ends with the session.
