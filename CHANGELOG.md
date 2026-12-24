<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:44.043320
+ Revised: 	2026/12/24 20:49:21.829936
-->

# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
