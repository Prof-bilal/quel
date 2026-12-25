//! Lazy `quel-studio` discovery helpers used by `/connect mcp`.
//!
//! Process spawn lives in [`crate::studio::mcp_client`]. Nothing here runs on
//! Quel startup.

pub use crate::studio::mcp_client::{
    QuelStudioClient, call_studio_tool, call_studio_tool_async, discover_quel_studio,
    mcp_connect_hint, run_launch_pack, setup_error as missing_studio_hint, shutdown_shared_studio,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_spawn_studio_on_discovery() {
        let _ = discover_quel_studio();
        assert!(
            !crate::studio::mcp_client::shared_studio_spawned(),
            "discovery must not spawn quel-studio"
        );
    }
}
