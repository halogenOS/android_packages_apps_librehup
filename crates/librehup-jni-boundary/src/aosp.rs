// SPDX-License-Identifier: GPL-3.0-only
use std::any::Any;
use std::error::Error;

use jni::errors::ErrorPolicy;
use jni::strings::{JNIStr, JNIString};
use jni::{Env, EnvUnowned, jni_str};
use librehup_cause_chain::CauseChain;

pub const ILLEGAL_STATE_EXCEPTION: &JNIStr = jni_str!("java/lang/IllegalStateException");

pub trait JavaFailure: Error + From<jni::errors::Error> + 'static {
    fn exception_class(&self) -> &'static JNIStr {
        ILLEGAL_STATE_EXCEPTION
    }
}

struct ThrowFailure;

impl<T: Default, E: JavaFailure> ErrorPolicy<T, E> for ThrowFailure {
    type Captures<'local: 'native, 'native> = ();

    fn on_error<'local: 'native, 'native>(
        env: &mut Env<'local>,
        _captures: &mut (),
        error: E,
    ) -> jni::errors::Result<T> {
        throw(
            env,
            error.exception_class(),
            &CauseChain(&error).to_string(),
        )
        .map(|()| T::default())
    }

    fn on_panic<'local: 'native, 'native>(
        env: &mut Env<'local>,
        _captures: &mut (),
        _payload: Box<dyn Any + Send + 'static>,
    ) -> jni::errors::Result<T> {
        throw(env, ILLEGAL_STATE_EXCEPTION, "the native entry panicked").map(|()| T::default())
    }
}

pub fn boundary<'local, T: Default, E: JavaFailure>(
    env: &mut EnvUnowned<'local>,
    call: impl FnOnce(&mut Env<'local>) -> Result<T, E>,
) -> T {
    env.with_env(call).resolve::<ThrowFailure>()
}

fn throw(env: &mut Env<'_>, class: &JNIStr, message: &str) -> jni::errors::Result<()> {
    if env.exception_check() {
        return Ok(());
    }
    match env.throw_new(class, JNIString::from(message)) {
        Ok(()) | Err(jni::errors::Error::JavaException) => Ok(()),
        Err(error) => Err(error),
    }
}
