# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

# NSIS branding defines for ClipDove.
#
# The structure is the one Mozilla's installer expects from any branding
# directory: the same define names, the same jobs. Only the values are ours.

# BrandFullNameInternal is used for some registry and file system values
# instead of BrandFullName and typically should not be modified.
!define BrandFullNameInternal "ClipDove"
!define BrandFullName         "ClipDove Browser"
!define CompanyName           "ClipDove"
!define URLInfoAbout          "https://github.com/zougar99/clipdove-browser"
!define URLUpdateInfo         "https://github.com/zougar99/clipdove-browser/releases"
!define HelpLink              "https://github.com/zougar99/clipdove-browser/blob/main/README.md"

; ClipDove has no download server of its own. These point at the project page
; so the installer never offers somebody else's browser.
!define URLStubDownloadX86     "https://github.com/zougar99/clipdove-browser"
!define URLStubDownloadAMD64   "https://github.com/zougar99/clipdove-browser"
!define URLStubDownloadAArch64 "https://github.com/zougar99/clipdove-browser"
!define URLManualDownload      "https://github.com/zougar99/clipdove-browser"
!define URLSystemRequirements  "https://github.com/zougar99/clipdove-browser/blob/main/README.md"
!define Channel "release"

# Dialog units are used so the UI displays correctly with the system's DPI
# settings.
!define PROFILE_CLEANUP_LABEL_TOP "50u"
!define PROFILE_CLEANUP_LABEL_LEFT "22u"
!define PROFILE_CLEANUP_LABEL_WIDTH "175u"
!define PROFILE_CLEANUP_LABEL_HEIGHT "100u"
!define PROFILE_CLEANUP_LABEL_ALIGN "left"
!define PROFILE_CLEANUP_CHECKBOX_LEFT "22u"
!define PROFILE_CLEANUP_CHECKBOX_WIDTH "175u"
!define PROFILE_CLEANUP_BUTTON_LEFT "22u"
!define INSTALL_HEADER_TOP "70u"
!define INSTALL_HEADER_LEFT "22u"
!define INSTALL_HEADER_WIDTH "180u"
!define INSTALL_HEADER_HEIGHT "100u"
!define INSTALL_BODY_LEFT "22u"
!define INSTALL_BODY_WIDTH "180u"
!define INSTALL_INSTALLING_TOP "115u"
!define INSTALL_INSTALLING_LEFT "270u"
!define INSTALL_INSTALLING_WIDTH "150u"
!define INSTALL_PROGRESS_BAR_TOP "100u"
!define INSTALL_PROGRESS_BAR_LEFT "270u"
!define INSTALL_PROGRESS_BAR_WIDTH "150u"
!define INSTALL_PROGRESS_BAR_HEIGHT "12u"

!define PROFILE_CLEANUP_CHECKBOX_TOP_MARGIN "12u"
!define PROFILE_CLEANUP_BUTTON_TOP_MARGIN "12u"
!define PROFILE_CLEANUP_BUTTON_X_PADDING "80u"
!define PROFILE_CLEANUP_BUTTON_Y_PADDING "8u"
!define INSTALL_BODY_TOP_MARGIN "20u"

# Font settings
!define INSTALL_HEADER_FONT_SIZE 20
!define INSTALL_HEADER_FONT_WEIGHT 600
!define INSTALL_INSTALLING_FONT_SIZE 15
!define INSTALL_INSTALLING_FONT_WEIGHT 600

# UI Colors
!define COMMON_TEXT_COLOR 0x000000
!define COMMON_BACKGROUND_COLOR 0xFFFFFF
!define INSTALL_INSTALLING_TEXT_COLOR 0xFFFFFF
# Written as 0x00BBGGRR because this is a COLORREF value (teal #0F766E).
!define PROGRESS_BAR_BACKGROUND_COLOR 0x6E760F
