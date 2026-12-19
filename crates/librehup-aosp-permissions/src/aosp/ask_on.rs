// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::{JObject, JString};
use jni::{Env, JValue, jni_sig, jni_str};
use librehup_aosp_host::{ApplicationError, call_java, with_application};
use librehup_permissions::Grant;

use super::{
    AskError, Host, PromptOn, RequestError, answer_of, current_grants, enter_request,
    missing_grants,
};
use crate::model::{Permission, Rationale};
use crate::no_longer_asked::{NoLongerAskedStore, grants_without_prompt, no_longer_asked_after};

/// # Errors
/// Returns a failed read of the granted permissions, a failed prompt, or a failed read or save of
/// `no_longer_asked`.
pub fn ask_on<S: NoLongerAskedStore>(
    activity: &JObject<'_>,
    permissions: &BTreeSet<Permission>,
    no_longer_asked: &mut S,
) -> Result<BTreeMap<Permission, Grant>, AskOnError<S::Error>> {
    ask_prompting_on(
        || {
            with_application(|env, _| {
                Ok::<_, jni::errors::Error>(PromptOn::Activity(Host {
                    vm: env.get_java_vm()?,
                    activity: env.new_global_ref(activity)?,
                }))
            })
            .map_err(AskOnError::Host)
        },
        permissions,
        no_longer_asked,
    )
}

/// # Errors
/// Returns a failed read of the granted permissions, a failed prompt, or a failed read or save of
/// `no_longer_asked`.
pub fn ask_on_launcher<S: NoLongerAskedStore>(
    permissions: &BTreeSet<Permission>,
    no_longer_asked: &mut S,
) -> Result<BTreeMap<Permission, Grant>, AskOnError<S::Error>> {
    ask_prompting_on(|| Ok(PromptOn::Launcher), permissions, no_longer_asked)
}

fn ask_prompting_on<S: NoLongerAskedStore>(
    prompt_on: impl FnOnce() -> Result<PromptOn, AskOnError<S::Error>>,
    permissions: &BTreeSet<Permission>,
    no_longer_asked: &mut S,
) -> Result<BTreeMap<Permission, Grant>, AskOnError<S::Error>> {
    let missing = missing_grants(permissions).map_err(AskOnError::Grants)?;
    let earlier = no_longer_asked.read().map_err(AskOnError::Read)?;
    let mut grants = permissions
        .difference(&missing)
        .map(|permission| (*permission, Grant::Granted))
        .collect::<BTreeMap<_, _>>();
    if !missing.is_empty() {
        let known = earlier.intersection(&missing).copied().collect();
        let response =
            answer_of(enter_request(prompt_on()?, missing, known)).map_err(AskOnError::Ask)?;
        grants.extend(response.answers().clone());
    }
    save_after(no_longer_asked, &earlier, &grants)?;
    Ok(grants)
}

/// # Errors
/// Returns a failed read of the granted permissions, or a failed read or save of
/// `no_longer_asked`.
pub fn current_answers<S: NoLongerAskedStore>(
    permissions: &BTreeSet<Permission>,
    no_longer_asked: &mut S,
) -> Result<BTreeMap<Permission, Grant>, AskOnError<S::Error>> {
    let granted = current_grants(permissions).map_err(AskOnError::Grants)?;
    let earlier = no_longer_asked.read().map_err(AskOnError::Read)?;
    let grants = grants_without_prompt(permissions, &granted, &earlier);
    save_after(no_longer_asked, &earlier, &grants)?;
    Ok(grants)
}

fn save_after<S: NoLongerAskedStore>(
    no_longer_asked: &mut S,
    earlier: &BTreeSet<Permission>,
    grants: &BTreeMap<Permission, Grant>,
) -> Result<(), AskOnError<S::Error>> {
    let later = no_longer_asked_after(earlier, grants);
    if later == *earlier {
        return Ok(());
    }
    no_longer_asked.save(&later).map_err(AskOnError::Save)
}

/// # Errors
/// Returns a failed read of the granted permissions or of `no_longer_asked`.
pub fn no_longer_asked<S: NoLongerAskedStore>(
    permissions: &BTreeSet<Permission>,
    no_longer_asked: &mut S,
) -> Result<BTreeSet<Permission>, AskOnError<S::Error>> {
    let stored = no_longer_asked.read().map_err(AskOnError::Read)?;
    let missing = missing_grants(permissions).map_err(AskOnError::Grants)?;
    Ok(stored.intersection(&missing).copied().collect())
}

pub(super) fn rationales_shown(
    host: &Host,
    permissions: &BTreeSet<Permission>,
) -> Result<BTreeSet<Permission>, RequestError> {
    let rationales = call_java(&host.vm, |env| {
        permissions
            .iter()
            .map(|permission| {
                let name = env.new_string(permission.manifest_name())?;
                Ok((*permission, rationale(env, &host.activity, &name)?))
            })
            .collect::<jni::errors::Result<Vec<_>>>()
    })
    .map_err(RequestError::Prompt)?;
    Ok(rationales
        .into_iter()
        .filter(|(_, rationale)| *rationale == Rationale::Shown)
        .map(|(permission, _)| permission)
        .collect())
}

pub(super) fn rationale(
    env: &mut Env<'_>,
    activity: &JObject<'_>,
    name: &JString<'_>,
) -> jni::errors::Result<Rationale> {
    let shown = env
        .call_method(
            activity,
            jni_str!("shouldShowRequestPermissionRationale"),
            jni_sig!("(Ljava/lang/String;)Z"),
            &[JValue::Object(name)],
        )?
        .z()?;
    Ok(if shown {
        Rationale::Shown
    } else {
        Rationale::Hidden
    })
}

#[derive(Debug)]
pub enum AskOnError<E> {
    Grants(RequestError),
    Read(E),
    Host(ApplicationError<jni::errors::Error>),
    Ask(AskError),
    Save(E),
}

impl<E> Display for AskOnError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Grants(_) => "cannot read the permissions granted",
            Self::Read(_) => "cannot read the permissions that the system no longer asks for",
            Self::Host(_) => "cannot record the activity for the permission prompt",
            Self::Ask(_) => "cannot ask for the permissions",
            Self::Save(_) => "cannot save the permissions that the system no longer asks for",
        })
    }
}

impl<E: StdError + 'static> StdError for AskOnError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Grants(error) => Some(error),
            Self::Read(error) | Self::Save(error) => Some(error),
            Self::Host(error) => Some(error),
            Self::Ask(error) => Some(error),
        }
    }
}
