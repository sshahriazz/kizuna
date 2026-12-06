//! A workspace's numbers (slice 4.6): the query's name and answers. The
//! payloads are in `stats.proto`.

/// `Command.type`: `FetchWorkspaceStats` → `WorkspaceStats` (needs
/// manage_workspace).
pub const FETCH_WORKSPACE_STATS: &str = "messaging.fetch_workspace_stats";
/// `WorkspaceStats` as the reply's `Any`.
pub const WORKSPACE_STATS_TYPE: &str = "type.googleapis.com/kizuna.messaging.v1.WorkspaceStats";
/// How many days "this week" is (UTC days, today included).
pub const WEEK_DAYS: i32 = 7;
/// Asking without manage_workspace.
pub const NO_STATS: &str = "You can't see this workspace's numbers.";
