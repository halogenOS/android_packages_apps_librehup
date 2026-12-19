// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, EnvUnowned, jni_sig, jni_str};
use lavashell_aosp::{
    CursorAnchor, EditedText, HostScreen, ImeEdit, InputClass, InputConnectionId,
    InputMethodControl, KeyEventError, KeyInput, TextInputBindingError, UiThread, UiThreadError,
    ViewInputMethod, ViewInputMethodError, begin_batch_edit, caps_mode_of, commit_text_of,
    cursor_updates_of, delete_surrounding_in_code_points_of, delete_surrounding_of,
    editor_action_of, end_batch_edit, extracted_text_object_of, fill_editor_info,
    finish_composing_text, key_input_of, set_composing_region_of, set_composing_text_of,
    set_selection_of, surrounding_text_object_of,
};
use lavashell_core::prelude::Key;
use librehup_aosp_host::{EntryError, boundary, catch_java_exception, log_warning};

type ScreenView = Arc<Global<JObject<'static>>>;

const NO_COMPOSITION: jint = -1;

struct ExtractedMonitor {
    connection_token: jlong,
    request_token: jint,
    screen: Arc<HostScreen>,
    class: InputClass,
}

struct SharedInputMethodInner {
    method: ViewInputMethod,
    ui_thread: UiThread,
    view: ScreenView,
    extracted_monitor: Mutex<Option<ExtractedMonitor>>,
}

#[derive(Clone)]
pub(crate) struct SharedInputMethod(Arc<SharedInputMethodInner>);

impl SharedInputMethod {
    fn set_extracted_monitor(&self, monitor: ExtractedMonitor) {
        let mut slot = self
            .0
            .extracted_monitor
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *slot = Some(monitor);
    }

    fn clear_extracted_monitor(&self) {
        let mut slot = self
            .0
            .extracted_monitor
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *slot = None;
    }

    fn clear_extracted_monitor_for(&self, connection_token: jlong) {
        let mut slot = self
            .0
            .extracted_monitor
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if slot
            .as_ref()
            .is_some_and(|monitor| monitor.connection_token == connection_token)
        {
            *slot = None;
        }
    }

    fn notify_extracted_if_monitored(&self, connection_token: jlong) {
        let matches = {
            let slot = self
                .0
                .extracted_monitor
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            slot.as_ref()
                .is_some_and(|monitor| monitor.connection_token == connection_token)
        };
        if matches {
            self.schedule_extracted_text_update();
        }
    }

    fn schedule_extracted_text_update(&self) {
        let snapshot = {
            let slot = self
                .0
                .extracted_monitor
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            slot.as_ref().map(|monitor| {
                (
                    monitor.connection_token,
                    monitor.request_token,
                    Arc::clone(&monitor.screen),
                    monitor.class,
                )
            })
        };
        let Some((connection_token, request_token, screen, class)) = snapshot else {
            return;
        };
        let inner = Arc::clone(&self.0);
        if let Err(error) = self.0.ui_thread.post(move |env| {
            let still_active = {
                let slot = inner
                    .extracted_monitor
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                slot.as_ref().is_some_and(|monitor| {
                    monitor.connection_token == connection_token
                        && monitor.request_token == request_token
                })
            };
            if !still_active {
                return;
            }
            let Ok(Some(edited)) = screen.edited_text() else {
                return;
            };
            if let Err(error) =
                push_extracted_text(env, inner.view.as_obj(), request_token, &edited, class)
            {
                log_warning(
                    "cannot update extracted text for the device input method",
                    &error,
                );
            }
        }) {
            log_warning(
                "cannot post extracted text update for the device input method",
                &error,
            );
        }
    }
}

impl InputMethodControl for SharedInputMethod {
    fn restart_input(&self) {
        self.clear_extracted_monitor();
        self.0.method.restart_input();
    }

    fn show_soft_input(&self) {
        self.0.method.show_soft_input();
    }

    fn hide_soft_input(&self) {
        self.0.method.hide_soft_input();
    }

    fn update_selection(&self, selection: Range<u32>, composing: Option<Range<u32>>) {
        self.0.method.update_selection(selection, composing);
        self.schedule_extracted_text_update();
    }

    fn update_cursor_anchor(&self, anchor: CursorAnchor) {
        self.0.method.update_cursor_anchor(anchor);
    }
}

fn push_extracted_text(
    env: &mut Env<'_>,
    view: &JObject<'_>,
    request_token: jint,
    edited: &EditedText,
    class: InputClass,
) -> Result<(), ExtractedUpdateError> {
    let slice = edited.extracted();
    let extracted =
        extracted_text_object_of(env, &slice, class).map_err(ExtractedUpdateError::Build)?;
    env.call_method(
        view,
        jni_str!("updateExtractedText"),
        jni_sig!("(ILandroid/view/inputmethod/ExtractedText;)V"),
        &[JValue::Int(request_token), JValue::Object(&extracted)],
    )
    .map(|_| ())
    .map_err(|error| ExtractedUpdateError::Deliver(catch_java_exception(env, error)))
}

#[derive(Debug)]
enum ExtractedUpdateError {
    Build(TextInputBindingError),
    Deliver(jni::errors::Error),
}

impl Display for ExtractedUpdateError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Build(_) => "cannot build extracted text for the device input method",
            Self::Deliver(_) => "cannot deliver extracted text to the device input method",
        })
    }
}

impl StdError for ExtractedUpdateError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Build(error) => Some(error),
            Self::Deliver(error) => Some(error),
        }
    }
}

struct RegisteredScreen {
    surface_id: u64,
    view: ScreenView,
    screen: Arc<HostScreen>,
    input_method: Option<SharedInputMethod>,
}

struct ActiveConnection {
    token: jlong,
    surface_id: u64,
    screen: Arc<HostScreen>,
    connection: InputConnectionId,
    class: InputClass,
    input_method: Option<SharedInputMethod>,
}

#[derive(Default)]
struct InputRegistry {
    screens: Vec<RegisteredScreen>,
    next_token: jlong,
    connections: Vec<ActiveConnection>,
}

static UI_THREAD: Mutex<Option<UiThread>> = Mutex::new(None);
static REGISTRY: Mutex<InputRegistry> = Mutex::new(InputRegistry {
    screens: Vec::new(),
    next_token: 0,
    connections: Vec::new(),
});

pub(crate) fn create_input_method(
    env: &mut Env<'_>,
    view: &JObject<'_>,
    global_view: ScreenView,
) -> Result<SharedInputMethod, InputMethodInitError> {
    let ui_thread = shared_ui_thread(env).map_err(InputMethodInitError::UiThread)?;
    let method =
        ViewInputMethod::new(env, view, ui_thread.clone()).map_err(InputMethodInitError::View)?;
    Ok(SharedInputMethod(Arc::new(SharedInputMethodInner {
        method,
        ui_thread,
        view: global_view,
        extracted_monitor: Mutex::new(None),
    })))
}

pub(crate) fn shared_ui_thread(env: &Env<'_>) -> Result<UiThread, UiThreadError> {
    let mut slot = UI_THREAD.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(existing) = slot.as_ref() {
        return Ok(existing.clone());
    }
    let created = UiThread::new(env)?;
    *slot = Some(created.clone());
    Ok(created)
}

pub(crate) fn register_screen(
    surface_id: u64,
    view: ScreenView,
    screen: Arc<HostScreen>,
    input_method: Option<SharedInputMethod>,
) {
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(existing) = registry
        .screens
        .iter_mut()
        .find(|entry| entry.surface_id == surface_id && Arc::ptr_eq(&entry.screen, &screen))
    {
        existing.view = view;
        return;
    }
    for entry in &registry.screens {
        if entry.surface_id == surface_id
            && let Some(method) = entry.input_method.as_ref()
        {
            method.clear_extracted_monitor();
        }
    }
    registry
        .screens
        .retain(|entry| entry.surface_id != surface_id);
    registry
        .connections
        .retain(|entry| entry.surface_id != surface_id || Arc::ptr_eq(&entry.screen, &screen));
    registry.screens.push(RegisteredScreen {
        surface_id,
        view,
        screen,
        input_method,
    });
}

pub(crate) fn unregister_screen(surface_id: u64) {
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    for entry in &registry.screens {
        if entry.surface_id == surface_id
            && let Some(method) = entry.input_method.as_ref()
        {
            method.clear_extracted_monitor();
        }
    }
    registry
        .screens
        .retain(|entry| entry.surface_id != surface_id);
    registry
        .connections
        .retain(|entry| entry.surface_id != surface_id);
}

struct ScreenHandle {
    surface_id: u64,
    screen: Arc<HostScreen>,
    input_method: Option<SharedInputMethod>,
}

fn lookup_screen(
    env: &mut Env<'_>,
    view: &JObject<'_>,
) -> Result<Option<ScreenHandle>, jni::errors::Error> {
    let candidates: Vec<(ScreenView, ScreenHandle)> = {
        let registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
        registry
            .screens
            .iter()
            .map(|entry| {
                (
                    Arc::clone(&entry.view),
                    ScreenHandle {
                        surface_id: entry.surface_id,
                        screen: Arc::clone(&entry.screen),
                        input_method: entry.input_method.clone(),
                    },
                )
            })
            .collect()
    };
    for (registered_view, handle) in candidates {
        if env.is_same_object(&*registered_view, view)? {
            return Ok(Some(handle));
        }
    }
    Ok(None)
}

fn lookup_connection(
    token: jlong,
) -> Option<(
    Arc<HostScreen>,
    InputConnectionId,
    InputClass,
    Option<SharedInputMethod>,
)> {
    let registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    registry
        .connections
        .iter()
        .find(|entry| entry.token == token)
        .map(|entry| {
            (
                Arc::clone(&entry.screen),
                entry.connection,
                entry.class,
                entry.input_method.clone(),
            )
        })
}

fn allocate_connection(
    surface_id: u64,
    screen: Arc<HostScreen>,
    connection: InputConnectionId,
    class: InputClass,
    input_method: Option<SharedInputMethod>,
) -> jlong {
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    registry.next_token = registry.next_token.wrapping_add(1);
    if registry.next_token <= 0 {
        registry.next_token = 1;
    }
    let token = registry.next_token;
    registry.connections.push(ActiveConnection {
        token,
        surface_id,
        screen,
        connection,
        class,
        input_method,
    });
    token
}

fn close_connection(token: jlong) {
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    for entry in &registry.connections {
        if entry.token == token
            && let Some(method) = entry.input_method.as_ref()
        {
            method.clear_extracted_monitor_for(token);
        }
    }
    registry.connections.retain(|entry| entry.token != token);
}

fn send_edit(token: jlong, edit: ImeEdit) -> jboolean {
    let Some((screen, connection, _, input_method)) = lookup_connection(token) else {
        return false;
    };
    let notify_extracted = !matches!(
        edit,
        ImeEdit::BeginBatchEdit | ImeEdit::RequestCursorUpdates(_)
    );
    screen.edit_text(connection, edit);
    if notify_extracted && let Some(method) = input_method {
        method.notify_extracted_if_monitored(token);
    }
    true
}

fn is_text_editor_key(input: &KeyInput) -> bool {
    input.stroke.text.is_some()
        || matches!(
            input.stroke.key,
            Some(
                Key::Character(_)
                    | Key::Backspace
                    | Key::Delete
                    | Key::Enter
                    | Key::Space
                    | Key::Left
                    | Key::Right
                    | Key::Home
                    | Key::End
            )
        )
}

fn composing_offsets(composing: Option<Range<u32>>) -> (jint, jint) {
    let Some(range) = composing else {
        return (NO_COMPOSITION, NO_COMPOSITION);
    };
    let (Ok(start), Ok(end)) = (jint::try_from(range.start), jint::try_from(range.end)) else {
        return (NO_COMPOSITION, NO_COMPOSITION);
    };
    if start > end {
        return (NO_COMPOSITION, NO_COMPOSITION);
    }
    (start, end)
}

#[derive(Debug)]
pub(crate) enum InputMethodInitError {
    UiThread(UiThreadError),
    View(ViewInputMethodError),
}

impl Display for InputMethodInitError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::UiThread(_) => "cannot attach the device input method to the UI thread",
            Self::View(_) => "cannot bind the device input method to the surface view",
        })
    }
}

impl StdError for InputMethodInitError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::UiThread(error) => Some(error),
            Self::View(error) => Some(error),
        }
    }
}

#[derive(Debug)]
enum TextInputError {
    Lookup(jni::errors::Error),
    Key(KeyEventError),
    Binding(TextInputBindingError),
    Answer(jni::errors::Error),
}

impl Display for TextInputError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Lookup(_) => "cannot match the device view for text input",
            Self::Key(_) => "cannot read a key event on the device screen",
            Self::Binding(_) => "cannot exchange text input data with the AOSP input method",
            Self::Answer(_) => "cannot build text input answer for the AOSP input method",
        })
    }
}

impl StdError for TextInputError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Lookup(error) | Self::Answer(error) => Some(error),
            Self::Key(error) => Some(error),
            Self::Binding(error) => Some(error),
        }
    }
}

// SAFETY: This uniquely exports NativeEntry.deviceKey with the JNI
// (JNIEnv, jobject, View, KeyEvent) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceKey")]
pub extern "system" fn device_key(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
    event: JObject<'_>,
) -> jboolean {
    boundary(&mut env, |env: &mut Env<'_>| {
        let Some(handle) = lookup_screen(env, &view)
            .map_err(|error| EntryError::Process(TextInputError::Lookup(error)))?
        else {
            return Ok(false);
        };
        if !matches!(handle.screen.editor_settings(), Ok(Some(_))) {
            return Ok(false);
        }
        let Some(input) = key_input_of(env, &event)
            .map_err(|error| EntryError::Process(TextInputError::Key(error)))?
        else {
            return Ok(false);
        };
        if !is_text_editor_key(&input) {
            return Ok(false);
        }
        handle.screen.key(input);
        Ok(true)
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceFocusChanged with the JNI
// (JNIEnv, jobject, View, boolean) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceFocusChanged")]
pub extern "system" fn device_focus_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
    focused: jboolean,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        if let Some(handle) = lookup_screen(env, &view)
            .map_err(|error| EntryError::Process(TextInputError::Lookup(error)))?
        {
            handle.screen.input_focus_changed(focused);
        }
        Ok(())
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceHasTextEditor with the JNI
// (JNIEnv, jobject, View) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceHasTextEditor")]
pub extern "system" fn device_has_text_editor(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
) -> jboolean {
    boundary(&mut env, |env: &mut Env<'_>| {
        let Some(handle) = lookup_screen(env, &view)
            .map_err(|error| EntryError::Process(TextInputError::Lookup(error)))?
        else {
            return Ok(false);
        };
        Ok(matches!(handle.screen.editor_settings(), Ok(Some(_))))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceCreateInputConnection with the JNI
// (JNIEnv, jobject, View, EditorInfo) -> long signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceCreateInputConnection")]
pub extern "system" fn device_create_input_connection(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
    info: JObject<'_>,
) -> jlong {
    boundary(&mut env, |env: &mut Env<'_>| {
        let Some(handle) = lookup_screen(env, &view)
            .map_err(|error| EntryError::Process(TextInputError::Lookup(error)))?
        else {
            return Ok(0);
        };
        let Ok(Some(settings)) = handle.screen.editor_settings() else {
            return Ok(0);
        };
        fill_editor_info(env, &settings, &info)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))?;
        Ok(allocate_connection(
            handle.surface_id,
            handle.screen,
            settings.connection,
            settings.class,
            handle.input_method,
        ))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputCommitText with the JNI
// (JNIEnv, jobject, long, CharSequence, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputCommitText")]
pub extern "system" fn device_input_commit_text(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    text: JObject<'_>,
    new_cursor: jint,
) -> jboolean {
    boundary(&mut env, |env: &mut Env<'_>| {
        let edit = commit_text_of(env, &text, new_cursor)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))?;
        Ok(send_edit(token, edit))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputSetComposingText with the JNI
// (JNIEnv, jobject, long, CharSequence, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputSetComposingText")]
pub extern "system" fn device_input_set_composing_text(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    text: JObject<'_>,
    new_cursor: jint,
) -> jboolean {
    boundary(&mut env, |env: &mut Env<'_>| {
        let edit = set_composing_text_of(env, &text, new_cursor)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))?;
        Ok(send_edit(token, edit))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputSetComposingRegion with the JNI
// (JNIEnv, jobject, long, int, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputSetComposingRegion")]
pub extern "system" fn device_input_set_composing_region(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    start: jint,
    end: jint,
) -> jboolean {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<jboolean, EntryError<TextInputError>> {
            Ok(send_edit(token, set_composing_region_of(start, end)))
        },
    )
}

// SAFETY: This uniquely exports NativeEntry.deviceInputFinishComposingText with the JNI
// (JNIEnv, jobject, long) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputFinishComposingText")]
pub extern "system" fn device_input_finish_composing_text(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
) -> jboolean {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<jboolean, EntryError<TextInputError>> {
            Ok(send_edit(token, finish_composing_text()))
        },
    )
}

// SAFETY: This uniquely exports NativeEntry.deviceInputDeleteSurrounding with the JNI
// (JNIEnv, jobject, long, int, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputDeleteSurrounding")]
pub extern "system" fn device_input_delete_surrounding(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    before: jint,
    after: jint,
) -> jboolean {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<jboolean, EntryError<TextInputError>> {
            Ok(delete_surrounding_of(before, after).is_some_and(|edit| send_edit(token, edit)))
        },
    )
}

// SAFETY: This uniquely exports NativeEntry.deviceInputDeleteSurroundingInCodePoints with the JNI
// (JNIEnv, jobject, long, int, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputDeleteSurroundingInCodePoints")]
pub extern "system" fn device_input_delete_surrounding_in_code_points(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    before: jint,
    after: jint,
) -> jboolean {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<jboolean, EntryError<TextInputError>> {
            Ok(delete_surrounding_in_code_points_of(before, after)
                .is_some_and(|edit| send_edit(token, edit)))
        },
    )
}

// SAFETY: This uniquely exports NativeEntry.deviceInputSetSelection with the JNI
// (JNIEnv, jobject, long, int, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputSetSelection")]
pub extern "system" fn device_input_set_selection(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    start: jint,
    end: jint,
) -> jboolean {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<jboolean, EntryError<TextInputError>> {
            Ok(set_selection_of(start, end).is_some_and(|edit| send_edit(token, edit)))
        },
    )
}

// SAFETY: This uniquely exports NativeEntry.deviceInputPerformEditorAction with the JNI
// (JNIEnv, jobject, long, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputPerformEditorAction")]
pub extern "system" fn device_input_perform_editor_action(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    action: jint,
) -> jboolean {
    boundary(&mut env, |env: &mut Env<'_>| {
        let edit = editor_action_of(env, action)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))?;
        Ok(edit.is_some_and(|edit| send_edit(token, edit)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputBeginBatchEdit with the JNI
// (JNIEnv, jobject, long) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputBeginBatchEdit")]
pub extern "system" fn device_input_begin_batch_edit(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
) -> jboolean {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<jboolean, EntryError<TextInputError>> {
            Ok(send_edit(token, begin_batch_edit()))
        },
    )
}

// SAFETY: This uniquely exports NativeEntry.deviceInputEndBatchEdit with the JNI
// (JNIEnv, jobject, long) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputEndBatchEdit")]
pub extern "system" fn device_input_end_batch_edit(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
) -> jboolean {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<jboolean, EntryError<TextInputError>> {
            Ok(send_edit(token, end_batch_edit()))
        },
    )
}

// SAFETY: This uniquely exports NativeEntry.deviceInputRequestCursorUpdates with the JNI
// (JNIEnv, jobject, long, int) -> boolean signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputRequestCursorUpdates")]
pub extern "system" fn device_input_request_cursor_updates(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    mode: jint,
) -> jboolean {
    boundary(&mut env, |env: &mut Env<'_>| {
        let edit = cursor_updates_of(env, mode)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))?;
        Ok(send_edit(token, edit))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputGetSurroundingText with the JNI
// (JNIEnv, jobject, long, int, int) -> SurroundingText signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputGetSurroundingText")]
pub extern "system" fn device_input_get_surrounding_text<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    token: jlong,
    before: jint,
    after: jint,
) -> JObject<'local> {
    boundary(&mut env, |env: &mut Env<'local>| {
        let (Ok(before), Ok(after)) = (u32::try_from(before), u32::try_from(after)) else {
            return Ok(JObject::null());
        };
        let Some((screen, _, _, _)) = lookup_connection(token) else {
            return Ok(JObject::null());
        };
        let Ok(Some(edited)) = screen.edited_text() else {
            return Ok(JObject::null());
        };
        let slice = edited.surrounding(before, after);
        surrounding_text_object_of(env, &slice)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputGetTextBeforeCursor with the JNI
// (JNIEnv, jobject, long, int) -> CharSequence signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputGetTextBeforeCursor")]
pub extern "system" fn device_input_get_text_before_cursor<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    token: jlong,
    length: jint,
) -> JObject<'local> {
    boundary(&mut env, |env: &mut Env<'local>| {
        let Ok(length) = u32::try_from(length) else {
            return Ok(JObject::null());
        };
        let Some((screen, _, _, _)) = lookup_connection(token) else {
            return Ok(JObject::null());
        };
        let Ok(Some(edited)) = screen.edited_text() else {
            return Ok(JObject::null());
        };
        env.new_string(edited.before_cursor(length))
            .map(JObject::from)
            .map_err(|error| EntryError::Process(TextInputError::Answer(error)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputGetTextAfterCursor with the JNI
// (JNIEnv, jobject, long, int) -> CharSequence signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputGetTextAfterCursor")]
pub extern "system" fn device_input_get_text_after_cursor<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    token: jlong,
    length: jint,
) -> JObject<'local> {
    boundary(&mut env, |env: &mut Env<'local>| {
        let Ok(length) = u32::try_from(length) else {
            return Ok(JObject::null());
        };
        let Some((screen, _, _, _)) = lookup_connection(token) else {
            return Ok(JObject::null());
        };
        let Ok(Some(edited)) = screen.edited_text() else {
            return Ok(JObject::null());
        };
        env.new_string(edited.after_cursor(length))
            .map(JObject::from)
            .map_err(|error| EntryError::Process(TextInputError::Answer(error)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputGetSelectedText with the JNI
// (JNIEnv, jobject, long) -> CharSequence signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputGetSelectedText")]
pub extern "system" fn device_input_get_selected_text<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    token: jlong,
) -> JObject<'local> {
    boundary(&mut env, |env: &mut Env<'local>| {
        let Some((screen, _, _, _)) = lookup_connection(token) else {
            return Ok(JObject::null());
        };
        let Ok(Some(edited)) = screen.edited_text() else {
            return Ok(JObject::null());
        };
        let Some(selected) = edited.selected() else {
            return Ok(JObject::null());
        };
        env.new_string(selected)
            .map(JObject::from)
            .map_err(|error| EntryError::Process(TextInputError::Answer(error)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputGetExtractedText with the JNI
// (JNIEnv, jobject, long, boolean, int) -> ExtractedText signature; safe wrappers preserve
// that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputGetExtractedText")]
pub extern "system" fn device_input_get_extracted_text<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    token: jlong,
    monitor: jboolean,
    request_token: jint,
) -> JObject<'local> {
    boundary(&mut env, |env: &mut Env<'local>| {
        let Some((screen, _, class, input_method)) = lookup_connection(token) else {
            return Ok(JObject::null());
        };
        let Ok(Some(edited)) = screen.edited_text() else {
            return Ok(JObject::null());
        };
        if monitor && let Some(method) = input_method {
            method.set_extracted_monitor(ExtractedMonitor {
                connection_token: token,
                request_token,
                screen: Arc::clone(&screen),
                class,
            });
        }
        let slice = edited.extracted();
        extracted_text_object_of(env, &slice, class)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputGetCursorCapsMode with the JNI
// (JNIEnv, jobject, long, int) -> int signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputGetCursorCapsMode")]
pub extern "system" fn device_input_get_cursor_caps_mode(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
    req_modes: jint,
) -> jint {
    boundary(&mut env, |env: &mut Env<'_>| {
        let Some((screen, _, _, _)) = lookup_connection(token) else {
            return Ok(0);
        };
        let Ok(Some(edited)) = screen.edited_text() else {
            return Ok(0);
        };
        caps_mode_of(env, &edited, req_modes)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputTakeSnapshot with the JNI
// (JNIEnv, jobject, long, int, int, int) -> TextSnapshot signature; safe wrappers preserve
// that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputTakeSnapshot")]
pub extern "system" fn device_input_take_snapshot<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    token: jlong,
    before: jint,
    after: jint,
    caps_modes: jint,
) -> JObject<'local> {
    boundary(&mut env, |env: &mut Env<'local>| {
        let (Ok(before), Ok(after)) = (u32::try_from(before), u32::try_from(after)) else {
            return Ok(JObject::null());
        };
        let Some((screen, _, _, _)) = lookup_connection(token) else {
            return Ok(JObject::null());
        };
        let Ok(Some(edited)) = screen.edited_text() else {
            return Ok(JObject::null());
        };
        let slice = edited.surrounding(before, after);
        let surrounding = surrounding_text_object_of(env, &slice)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))?;
        let (comp_start, comp_end) = composing_offsets(edited.composing());
        let caps = caps_mode_of(env, &edited, caps_modes)
            .map_err(|error| EntryError::Process(TextInputError::Binding(error)))?;
        env.new_object(
            jni_str!("android/view/inputmethod/TextSnapshot"),
            jni_sig!("(Landroid/view/inputmethod/SurroundingText;III)V"),
            &[
                JValue::Object(&surrounding),
                JValue::Int(comp_start),
                JValue::Int(comp_end),
                JValue::Int(caps),
            ],
        )
        .map_err(|error| EntryError::Process(TextInputError::Answer(error)))
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceInputCloseConnection with the JNI
// (JNIEnv, jobject, long) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceInputCloseConnection")]
pub extern "system" fn device_input_close_connection(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    token: jlong,
) {
    boundary(
        &mut env,
        |_env: &mut Env<'_>| -> Result<(), EntryError<TextInputError>> {
            close_connection(token);
            Ok(())
        },
    );
}
