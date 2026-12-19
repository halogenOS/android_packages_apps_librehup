// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{JObject, JObjectArray};
use jni::{Env, bind_java_type};
use librehup_hosted_apps::{
    DeclaredParts, ListedService, PartDeclaration, ServiceName, StartTag, read_declared_parts,
};

use crate::aosp::BinderError;
use crate::aosp::constants::{END_DOCUMENT, MANIFEST, START_TAG};
use crate::aosp::optional_string;

bind_java_type! {
    ServiceInfo => android.content.pm.ServiceInfo,
    type_map = {
        XmlResourceParser => android.content.res.XmlResourceParser,
    },
    fields {
        package_name { sig = JString, get = package_name },
        name { sig = JString, get = name },
        permission { sig = JString, get = permission },
    },
    methods {
        fn load_xml_meta_data(
            package_manager: android.content.pm.PackageManager,
            name: JString,
        ) -> XmlResourceParser,
    },
}

bind_java_type! {
    XmlResourceParser => android.content.res.XmlResourceParser,
    methods {
        fn next() -> jint,
        fn get_depth() -> jint,
        fn get_name() -> JString,
        fn close(),
    },
}

pub(crate) fn read_services(
    env: &mut Env<'_>,
    services: &JObjectArray<'_>,
    package_manager: &JObject<'_>,
) -> jni::errors::Result<Vec<ListedService<BinderError>>> {
    (0..services.len(env)?)
        .map(|index| {
            let service = services.get_element(env, index)?;
            let service = env.as_cast::<ServiceInfo>(&service)?;
            let package = service.package_name(env)?.try_to_string(env)?;
            let class = service.name(env)?.try_to_string(env)?;
            let permission = service.permission(env)?;
            let parts = match declared_parts(env, &service, package_manager) {
                Ok(parts) => PartDeclaration::Read(parts),
                Err(error) => PartDeclaration::Unreadable(BinderError::Manifest(error)),
            };
            Ok(ListedService {
                name: ServiceName::new(package, class),
                permission: optional_string(env, &permission)?,
                parts,
            })
        })
        .collect()
}

fn declared_parts(
    env: &mut Env<'_>,
    service: &ServiceInfo<'_>,
    package_manager: &JObject<'_>,
) -> jni::errors::Result<DeclaredParts> {
    let manifest = env.new_string(MANIFEST)?;
    let parser = service
        .load_xml_meta_data(env, package_manager, &manifest)
        .map_err(|error| caught(env, error))?;
    if parser.is_null() {
        return Ok(DeclaredParts::default());
    }
    let tags = std::iter::from_fn(|| next_tag(env, &parser).transpose());
    let declared = read_declared_parts(tags).map_err(|error| caught(env, error));
    parser.close(env)?;
    declared
}

fn next_tag(
    env: &mut Env<'_>,
    parser: &XmlResourceParser<'_>,
) -> jni::errors::Result<Option<StartTag>> {
    loop {
        match parser.next(env)? {
            END_DOCUMENT => return Ok(None),
            START_TAG => {
                let name = parser.get_name(env)?.try_to_string(env)?;
                let depth = parser.get_depth(env)?;
                return Ok(Some(StartTag { name, depth }));
            }
            _ => {}
        }
    }
}

fn caught(env: &Env<'_>, error: jni::errors::Error) -> jni::errors::Error {
    env.exception_catch().err().unwrap_or(error)
}
