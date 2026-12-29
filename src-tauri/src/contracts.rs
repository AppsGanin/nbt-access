use serde::{Deserialize, Serialize};
use specta::Type;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Target {
    pub device: String,
    pub identity: String,
    pub size: u64,
}

#[derive(Clone, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VolumeIssue {
    ReadOnly,
    Size,
    Partitions,
    Permission,
    TimedOut,
    MissingTool,
    Unreadable,
    Unsupported,
}
#[derive(Clone, Serialize, Type, PartialEq, Eq)]
pub struct Volume {
    pub issue: Option<VolumeIssue>,
    pub name: String,
    pub path: String,
    pub fs: String,
    pub scheme: Option<String>,
    pub read_only: bool,
    pub capacity: u64,
    pub free: u64,
    pub target: Option<Target>,
    pub patch_ready: bool,
}

#[derive(Clone, Serialize, Type, PartialEq, Eq)]
pub struct Adapter {
    pub(crate) name: String,
    pub(crate) address: String,
    pub(crate) local: bool,
}

#[derive(Clone, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    Unknown,
    Absent,
    Disconnected,
    Waiting,
    Addressed,
    Local,
    Ambiguous,
}
#[derive(Clone, Serialize, Type, PartialEq, Eq)]
pub struct Snapshot {
    pub link: Link,
    pub os: String,
    pub volumes: Vec<Volume>,
    pub adapters: Vec<Adapter>,
}

#[derive(Serialize, Type)]
pub struct InventoryDelta {
    pub link: Option<Link>,
    pub revision: String,
    pub os: Option<String>,
    pub volumes: Option<Vec<Volume>>,
    pub adapters: Option<Vec<Adapter>>,
}
#[derive(Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Ready,
    AuthorizationRequired,
}
#[derive(Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DeviceError {
    PermissionDenied,
    MediaChanged,
    EjectFailed,
    DeviceBusy,
    Timeout,
    InventoryTimeout,
    Cancelled,
    MissingTool,
    FormatFailed(String),
    Busy,
    Unavailable,
}
impl InventoryDelta {
    pub fn empty(revision: u64) -> Self {
        Self {
            revision: revision.to_string(),
            link: None,
            volumes: None,
            adapters: None,
            os: None,
        }
    }
    pub fn changed(&self) -> bool {
        self.link.is_some()
            || self.volumes.is_some()
            || self.adapters.is_some()
            || self.os.is_some()
    }
    pub fn between(prev: Option<&Snapshot>, next: &Snapshot, revision: u64) -> Self {
        Self {
            revision: revision.to_string(),
            link: prev
                .is_none_or(|d| d.link != next.link)
                .then(|| next.link.clone()),
            os: prev
                .is_none_or(|d| d.os != next.os)
                .then(|| next.os.clone()),
            volumes: prev
                .is_none_or(|d| d.volumes != next.volumes)
                .then(|| next.volumes.clone()),
            adapters: prev
                .is_none_or(|d| d.adapters != next.adapters)
                .then(|| next.adapters.clone()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Snapshot {
        Snapshot {
            link: Link::Local,
            os: "test".into(),
            volumes: vec![],
            adapters: vec![Adapter {
                name: "Ethernet".into(),
                address: "169.254.1.1/16".into(),
                local: true,
            }],
        }
    }
    #[test]
    fn unchanged_inventory_sends_no_lists() {
        assert!(!InventoryDelta::empty(0).changed());
        let s = example();
        let delta = InventoryDelta::between(Some(&s), &s, 1);
        assert!(delta.os.is_none() && delta.volumes.is_none() && delta.adapters.is_none());
    }
    #[test]
    fn disconnect_sends_empty_list() {
        let old = example();
        let mut next = old.clone();
        next.adapters.clear();
        let delta = InventoryDelta::between(Some(&old), &next, 2);
        assert!(delta.changed());
        assert!(delta.volumes.is_none() && delta.adapters.unwrap().is_empty());
    }
    #[test]
    fn new_client_gets_every_section() {
        let delta = InventoryDelta::between(None, &example(), 3);
        assert!(delta.volumes.is_some() && delta.adapters.is_some() && delta.os.is_some());
    }
    #[test]
    fn permission_code_matches_client() {
        assert_eq!(
            serde_json::to_value(DeviceError::PermissionDenied).unwrap(),
            "permission_denied"
        );
    }
}
