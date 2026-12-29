// SPDX-License-Identifier: GPL-3.0-only
// Local login implementation is excluded from version control.
#[cfg(quantfalcon_private_login)]
include!("../../private/request.rs");
#[cfg(not(quantfalcon_private_login))]
include!("public/request.rs");
