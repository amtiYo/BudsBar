# Privacy policy

BudsBar has no accounts, no ads and no telemetry. Nobody, including the author, gets any data about you from it.

## What stays on your computer

The folder `%APPDATA%\BudsBar` holds:

- `BudsBar.ini`: your settings, the Bluetooth address of the headphones, the last charge, how fast each part of it goes and comes back, how long they lasted in each month, and since when they have been in the case;
- `crash.txt`: the reason of the last crash, if there was one;
- `history.txt`: a log of the charge, only if you created this file yourself.

Delete the folder, and nothing is left. The version from the Microsoft Store keeps it inside its package, and Windows removes it together with the program.

## What goes out

The version from GitHub asks `api.github.com` about a new release every four hours and downloads it from GitHub when there is one. GitHub sees your IP address and the version of BudsBar, as with any request, and handles them under [its own privacy policy](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement). Turn off "Update automatically" in the settings, and there are no requests until you click the version there yourself: then it asks once.

Versions from the Microsoft Store, winget and Scoop never use the network: updates come from there.

"Copy report" in the settings puts a text on the clipboard: versions of BudsBar and Windows, names of connected Bluetooth devices and what the widget shows. It has no Bluetooth addresses and goes nowhere until you paste it somewhere.

## Questions

[Open an issue](https://github.com/megatocha/BudsBar/issues). This file was last changed on 26 December 2026, its history is on GitHub.
