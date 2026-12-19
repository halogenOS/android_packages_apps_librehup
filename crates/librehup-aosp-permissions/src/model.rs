// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

#[cfg(target_os = "android")]
use librehup_aosp_host::JavaException;
use librehup_permissions::Grant;

#[cfg(target_os = "android")]
use crate::constants;

macro_rules! permissions {
    ($($permission:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
        pub enum Permission {
            $($permission),+
        }

        impl Permission {
            pub const ALL: &[Self] = &[$(Self::$permission),+];
        }
    };
}

permissions!(
    PostNotifications,
    BluetoothConnect,
    NearbyWifiDevices,
    RecordAudio,
);

impl Permission {
    pub const NEARBY_DEVICES: [Self; 2] = [Self::BluetoothConnect, Self::NearbyWifiDevices];
}

#[cfg(target_os = "android")]
impl Permission {
    #[must_use]
    pub const fn manifest_name(self) -> &'static str {
        match self {
            Self::PostNotifications => constants::POST_NOTIFICATIONS,
            Self::BluetoothConnect => constants::BLUETOOTH_CONNECT,
            Self::NearbyWifiDevices => constants::NEARBY_WIFI_DEVICES,
            Self::RecordAudio => constants::RECORD_AUDIO,
        }
    }

    #[must_use]
    pub fn from_manifest_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|permission| permission.manifest_name() == name)
    }
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PromptAnswer {
    Allowed,
    Refused { rationale_after: Rationale },
}

#[cfg(any(target_os = "android", test))]
impl PromptAnswer {
    pub(crate) const fn grant(self, rationale_before: Rationale, stored: StoredRefusal) -> Grant {
        match (self, rationale_before, stored) {
            (Self::Allowed, _, _) => Grant::Granted,
            (
                Self::Refused {
                    rationale_after: Rationale::Hidden,
                },
                Rationale::Shown,
                _,
            )
            | (
                Self::Refused {
                    rationale_after: Rationale::Hidden,
                },
                Rationale::Hidden,
                StoredRefusal::NoLongerAsked,
            ) => Grant::DeniedNoLongerAsked,
            (Self::Refused { .. }, _, _) => Grant::Denied,
        }
    }
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Rationale {
    Shown,
    Hidden,
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StoredRefusal {
    NoLongerAsked,
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct RequestId(u16);

impl RequestId {
    #[cfg(test)]
    pub(crate) const fn new(value: u16) -> Self {
        Self(value)
    }

    #[cfg(any(target_os = "android", test))]
    pub(crate) const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }

    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self.0
    }

    #[cfg(target_os = "android")]
    pub(crate) fn from_request_code(value: i32) -> Option<Self> {
        u16::try_from(value).ok().map(Self)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PermissionResponse {
    request_id: RequestId,
    answers: BTreeMap<Permission, Grant>,
}

impl PermissionResponse {
    #[must_use]
    pub const fn request_id(&self) -> RequestId {
        self.request_id
    }

    #[must_use]
    pub const fn answers(&self) -> &BTreeMap<Permission, Grant> {
        &self.answers
    }

    #[cfg(any(target_os = "android", test))]
    pub(crate) fn new(
        request_id: RequestId,
        expected: BTreeSet<Permission>,
        answers: Vec<(Permission, Grant)>,
    ) -> Result<Self, AnswerError> {
        let mut mapped = BTreeMap::new();
        for (permission, grant) in answers {
            if mapped.insert(permission, grant).is_some() {
                return Err(AnswerError::DuplicatePermission(permission));
            }
        }
        let answered = mapped.keys().copied().collect::<BTreeSet<_>>();
        if answered != expected {
            return Err(AnswerError::PermissionsChanged { expected, answered });
        }
        Ok(Self {
            request_id,
            answers: mapped,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnswerError {
    HostLost,
    Interrupted,
    #[cfg(target_os = "android")]
    Prompt(JavaException),
    AnswerCountMismatch {
        permissions: usize,
        grants: usize,
    },
    UnknownPermission(String),
    DuplicatePermission(Permission),
    PermissionsChanged {
        expected: BTreeSet<Permission>,
        answered: BTreeSet<Permission>,
    },
}

impl Display for AnswerError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HostLost => {
                formatter.write_str("the activity for the permission request was destroyed")
            }
            Self::Interrupted => {
                formatter.write_str("the system interrupted the permission prompt")
            }
            #[cfg(target_os = "android")]
            Self::Prompt(_) => formatter.write_str("the permission prompt failed"),
            Self::AnswerCountMismatch {
                permissions,
                grants,
            } => write!(
                formatter,
                "the answer has {grants} grants for {permissions} permissions"
            ),
            Self::UnknownPermission(name) => {
                write!(formatter, "the answer contains unknown permission {name}")
            }
            Self::DuplicatePermission(permission) => {
                write!(
                    formatter,
                    "the answer contains {permission:?} more than once"
                )
            }
            Self::PermissionsChanged { expected, answered } => write!(
                formatter,
                "the answer covers {answered:?}, but the request specified {expected:?}"
            ),
        }
    }
}

impl StdError for AnswerError {
    #[cfg(target_os = "android")]
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Prompt(error) => Some(error),
            _ => None,
        }
    }
}
