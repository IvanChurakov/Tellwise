//! Language models: Claude (Anthropic Messages API) and Gemini (Google), request building,
//! streaming, and passing a request on when one model fails.

pub mod claude;
#[cfg(test)]
mod claude_tests;
#[cfg(test)]
pub mod fake_server;
pub mod gemini;
pub mod models;
pub mod prompt;
pub mod relay;
pub mod source;
pub mod sse;
