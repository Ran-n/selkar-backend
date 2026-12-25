<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:44.043320
+ Revised: 	2026/12/26 00:30:40.265263
-->

# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.1] - 2026-12-26

### Changed

- Updated the GitHub actions of the release and the checks to ones that run on a supported Node.

### Fixed

- Fixed sharing out by a limit taking very long, with the preorder held up meanwhile, when there were very many units for few
  people.
- Fixed settling many sign-ups at once getting much slower the more there were.

## [0.2.0] - 2026-12-25

### Added

- Added `PUT /api/v1/preorders/{id}/sharing`: the vendor chooses to give everyone what they asked for or up to a limit, and the
  server works out who gets how many, again whenever the total or the sign-ups change.
- Added the `share_changed` notification, with the new number of units in `quantity`.
- Added `can_sign_up` to preorders and to the filters of their list.

### Changed

- Let vendors change a preorder's total up or down until the units arrive; from then on it is settled.
- Made priority accounts the first to get units and the last to lose them, within the total. Late ones wait for the vendor
  like everyone, and only until the units are shared out.
- Hid who has priority from everyone but admins, in every answer.
- Listed a preorder's sign-ups for its vendor by name, with `buyer_name` instead of the account, and without times.
- Made the `id` of a sign-up in answers a random number, which doesn't tell the order people signed up in.
- Made `bulk-status` answer 204 without the sign-ups that changed.

### Removed

- Removed `PUT /api/v1/preorders/{id}/allocation`, where the vendor wrote each person's units.
- Removed going over a preorder's total, with its `over_stock_quantity`.
- Removed the notifications `over_stock` and `late_priority`.

## [0.1.1] - 2026-12-24

### Fixed

- Fixed two lines of the deploy scripts that the release's own check refused, so 0.1.0 was tagged but never built.

## [0.1.0] - 2026-12-24

### Added

- Added serving the web app from the same address as the API, with `SELKAR_SITE_DIR`.
- Added Linux binaries for each release, and scripts to deploy them and the web app, go back a release and back up the database.
- Added a year-long sign-in for phones that get pushes, so units that take months to arrive are still announced.
- Added listing preorders by several statuses at once, so priority accounts can find the ones that closed.
- Added notifications about sign-ups, preorders and shops, with pushes to Android phones and a choice of which to get; a push names its entry,
  so opening it marks it read.
- Added accounts, sign-in and vendor profiles, which an admin approves.
- Added sign-ups, vendor allocation and priority accounts that always get their units.
- Added preorders with statuses, history and a search.
- Added priority accounts, a type that only admins give.
- Added limits on sign-in and sign-up tries, by email and by address.
- Added the project skeleton and the health check.
