# Privacy Policy

Hardware Info displays hardware information and sensor readings on your computer. It does not send
those readings or hardware details to anyone, and it has no telemetry, accounts or advertising.

## Hardware information

The app reads hardware specifications, device capabilities and available sensor readings to display
them. It does not read serial numbers, asset tags, unique IDs, MAC addresses, or computer, user or
domain names. Readings and device details are not saved by the app; optional low and high readings
are kept only while the window is open.

## Settings and clipboard

The window saves your preferences, including display, layout and release-check settings, in your
Windows user profile. Reset to defaults removes them. The terminal tool does not save settings.

When you choose Copy, the selected visible information is placed on the Windows clipboard. Windows
clipboard history, synchronization or other clipboard tools may retain or share it according to your
settings.

## Release checks

Release checks are **off by default**. If you choose Release or Pre-release in Settings, the window
can check GitHub for newer versions at startup and when you request a check. The change takes effect
at the next startup. The terminal tool does not make these requests.

The request does not include your readings, hardware details, identifiers, settings or installed
version. GitHub can see your public IP address, request time and normal request metadata. The app
does not download or install updates, and it does not save release-check results.

## Links and administrator access

When you choose a link in About, Windows may open the policy in a text editor or open a page in your
browser. If the local policy is missing, the policy link opens GitHub instead. Your browser makes its
own request, and the website can see your public IP address and normal browser request metadata and
may use browser cookies.

The window asks for administrator access by default to access supported sensors. You can decline
or choose Standard user in Settings; readings that require administrator access may be unavailable.

For implementation details and privacy safeguards, see the
[privacy engineering reference](privacy-technical.md).
