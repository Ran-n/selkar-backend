/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:03:07.231591
+ Revised: 	2026/12/24 14:03:07.231591
*/

//! Where a request comes from. In production the server listens only on its own computer, behind the Cloudflare tunnel,
//! so `CF-Connecting-IP` can be trusted; without it the socket's address counts.

use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;

use crate::Place;

const HEADER: &str = "cf-connecting-ip";

/// The client's place.
pub struct From(pub Place);

impl<S: Send + Sync> FromRequestParts<S> for From {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        let header = parts
            .headers
            .get(HEADER)
            .and_then(|value| value.to_str().ok()?.trim().parse::<IpAddr>().ok());
        let socket = || {
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|info| info.0.ip())
        };
        Ok(Self(
            header.or_else(socket).unwrap_or(Ipv4Addr::UNSPECIFIED.into()).into(),
        ))
    }
}
