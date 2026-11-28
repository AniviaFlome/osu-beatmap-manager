use anyhow::{anyhow, bail, Result};
use realm_sys as ffi;
use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;

fn last_realm_error(context: &str) -> anyhow::Error {
    let mut err = ffi::realm_error_t::default();
    let has_err = unsafe { ffi::realm_get_last_error(&mut err) };
    if has_err && !err.message.is_null() {
        let msg = unsafe { CStr::from_ptr(err.message) }.to_string_lossy();
        anyhow!("{context}: {msg}")
    } else {
        anyhow!("{context}: unknown Realm error")
    }
}

pub struct RealmDb {
    ptr: *mut ffi::realm_t,
}

impl Drop for RealmDb {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { ffi::realm_release(self.ptr as *mut _) };
        }
    }
}

unsafe extern "C" fn dummy_is_on_thread(_userdata: *mut std::ffi::c_void) -> bool {
    true
}

unsafe extern "C" fn dummy_is_same_as(
    _u1: *const std::ffi::c_void,
    _u2: *const std::ffi::c_void,
) -> bool {
    true
}

unsafe extern "C" fn dummy_can_deliver(_userdata: *mut std::ffi::c_void) -> bool {
    false
}

impl RealmDb {
    pub fn open_readonly(path: &Path) -> Result<Self> {
        let path_str = path
            .to_str()
            .ok_or_else(|| anyhow!("Non-UTF-8 path: {}", path.display()))?;
        let c_path = CString::new(path_str)?;

        let config = unsafe { ffi::realm_config_new() };
        if config.is_null() {
            return Err(last_realm_error("Failed to create realm_config"));
        }

        let scheduler = unsafe {
            ffi::realm_scheduler_new(
                ptr::null_mut(),
                None,
                None,
                Some(dummy_is_on_thread),
                Some(dummy_is_same_as),
                Some(dummy_can_deliver),
            )
        };
        if scheduler.is_null() {
            unsafe { ffi::realm_release(config as *mut _) };
            return Err(last_realm_error("Failed to create realm_scheduler"));
        }

        let realm_ptr = unsafe {
            ffi::realm_config_set_path(config, c_path.as_ptr());
            ffi::realm_config_set_schema_mode(
                config,
                ffi::realm_schema_mode_RLM_SCHEMA_MODE_IMMUTABLE,
            );
            ffi::realm_config_set_automatic_change_notifications(config, false);
            ffi::realm_config_set_scheduler(config, scheduler);

            let realm = ffi::realm_open(config);
            ffi::realm_release(scheduler as *mut _);
            ffi::realm_release(config as *mut _);
            realm
        };

        if realm_ptr.is_null() {
            return Err(last_realm_error(&format!(
                "Failed to open {}",
                path.display()
            )));
        }

        Ok(Self { ptr: realm_ptr })
    }

    pub fn find_class(&self, name: &str) -> Result<Option<ffi::realm_class_key_t>> {
        let c_name = CString::new(name)?;
        let mut found = false;
        let mut info = ffi::realm_class_info_t::default();

        let ok = unsafe { ffi::realm_find_class(self.ptr, c_name.as_ptr(), &mut found, &mut info) };
        if !ok {
            return Err(last_realm_error(&format!("realm_find_class({name})")));
        }

        Ok(if found { Some(info.key) } else { None })
    }

    pub fn require_class(&self, name: &str) -> Result<ffi::realm_class_key_t> {
        self.find_class(name)?
            .ok_or_else(|| anyhow!("Class '{name}' not found in client.realm"))
    }

    pub fn find_property(
        &self,
        class_key: ffi::realm_class_key_t,
        name: &str,
    ) -> Result<Option<ffi::realm_property_key_t>> {
        let c_name = CString::new(name)?;
        let mut found = false;
        let mut info = ffi::realm_property_info_t::default();

        let ok = unsafe {
            ffi::realm_find_property(self.ptr, class_key, c_name.as_ptr(), &mut found, &mut info)
        };
        if !ok {
            return Err(last_realm_error(&format!("realm_find_property({name})")));
        }

        Ok(if found { Some(info.key) } else { None })
    }

    pub fn require_property(
        &self,
        class_key: ffi::realm_class_key_t,
        name: &str,
    ) -> Result<ffi::realm_property_key_t> {
        self.find_property(class_key, name)?
            .ok_or_else(|| anyhow!("Property '{name}' not found on class key {class_key}"))
    }

    pub fn all_objects(&self, class_key: ffi::realm_class_key_t) -> Result<RealmResults> {
        let results = unsafe { ffi::realm_object_find_all(self.ptr, class_key) };
        if results.is_null() {
            return Err(last_realm_error("realm_object_find_all"));
        }
        Ok(RealmResults { ptr: results })
    }
}

pub struct RealmResults {
    ptr: *mut ffi::realm_results_t,
}

impl Drop for RealmResults {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { ffi::realm_release(self.ptr as *mut _) };
        }
    }
}

impl RealmResults {
    pub fn count(&self) -> Result<usize> {
        let mut count: usize = 0;
        let ok = unsafe { ffi::realm_results_count(self.ptr, &mut count) };
        if !ok {
            return Err(last_realm_error("realm_results_count"));
        }
        Ok(count)
    }

    pub fn get_object(&self, index: usize) -> Result<RealmObject> {
        let obj = unsafe { ffi::realm_results_get_object(self.ptr, index) };
        if obj.is_null() {
            return Err(last_realm_error(&format!(
                "realm_results_get_object({index})"
            )));
        }
        Ok(RealmObject { ptr: obj })
    }
}

pub struct RealmObject {
    ptr: *mut ffi::realm_object_t,
}

impl Drop for RealmObject {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { ffi::realm_release(self.ptr as *mut _) };
        }
    }
}

impl RealmObject {
    fn get_raw_value(&self, prop_key: ffi::realm_property_key_t) -> Result<ffi::realm_value_t> {
        let mut val = ffi::realm_value_t::default();
        let ok = unsafe { ffi::realm_get_value(self.ptr, prop_key, &mut val) };
        if !ok {
            return Err(last_realm_error("realm_get_value"));
        }
        Ok(val)
    }

    pub fn get_string(&self, prop_key: ffi::realm_property_key_t) -> Result<Option<String>> {
        let val = self.get_raw_value(prop_key)?;
        value_to_string(&val)
    }

    pub fn get_i64(&self, prop_key: ffi::realm_property_key_t) -> Result<Option<i64>> {
        let val = self.get_raw_value(prop_key)?;
        match val.type_ {
            ffi::realm_value_type_RLM_TYPE_NULL => Ok(None),
            ffi::realm_value_type_RLM_TYPE_INT => Ok(Some(unsafe { val.__bindgen_anon_1.integer })),
            other => bail!("Expected INT property, got Realm type {other}"),
        }
    }

    pub fn get_f32(&self, prop_key: ffi::realm_property_key_t) -> Result<Option<f32>> {
        let val = self.get_raw_value(prop_key)?;
        match val.type_ {
            ffi::realm_value_type_RLM_TYPE_NULL => Ok(None),
            ffi::realm_value_type_RLM_TYPE_FLOAT => Ok(Some(unsafe { val.__bindgen_anon_1.fnum })),
            ffi::realm_value_type_RLM_TYPE_DOUBLE => Ok(Some(unsafe { val.__bindgen_anon_1.dnum as f32 })),
            other => bail!("Expected FLOAT property, got Realm type {other}"),
        }
    }

    pub fn get_f64(&self, prop_key: ffi::realm_property_key_t) -> Result<Option<f64>> {
        let val = self.get_raw_value(prop_key)?;
        match val.type_ {
            ffi::realm_value_type_RLM_TYPE_NULL => Ok(None),
            ffi::realm_value_type_RLM_TYPE_DOUBLE => Ok(Some(unsafe { val.__bindgen_anon_1.dnum })),
            ffi::realm_value_type_RLM_TYPE_FLOAT => Ok(Some(unsafe { val.__bindgen_anon_1.fnum as f64 })),
            other => bail!("Expected DOUBLE property, got Realm type {other}"),
        }
    }

    pub fn get_linked_object(
        &self,
        prop_key: ffi::realm_property_key_t,
    ) -> Result<Option<RealmObject>> {
        let linked = unsafe { ffi::realm_get_linked_object(self.ptr, prop_key) };
        if linked.is_null() {
            // realm_get_linked_object returns NULL for a null link (no error) or on actual error.
            let mut err = ffi::realm_error_t::default();
            let has_err = unsafe { ffi::realm_get_last_error(&mut err) };
            if has_err && err.error != ffi::realm_errno_RLM_ERR_NONE {
                let msg = if !err.message.is_null() {
                    unsafe { CStr::from_ptr(err.message) }
                        .to_string_lossy()
                        .into_owned()
                } else {
                    "unknown Realm error".to_string()
                };
                bail!("realm_get_linked_object failed: {msg}");
            }
            return Ok(None);
        }
        Ok(Some(RealmObject { ptr: linked }))
    }

    pub fn get_string_list(&self, prop_key: ffi::realm_property_key_t) -> Result<Vec<String>> {
        let list = unsafe { ffi::realm_get_list(self.ptr, prop_key) };
        if list.is_null() {
            return Err(last_realm_error("realm_get_list"));
        }

        struct ListGuard(*mut ffi::realm_list_t);
        impl Drop for ListGuard {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe { ffi::realm_release(self.0 as *mut _) };
                }
            }
        }
        let _guard = ListGuard(list);

        let mut size: usize = 0;
        let ok = unsafe { ffi::realm_list_size(list, &mut size) };
        if !ok {
            return Err(last_realm_error("realm_list_size"));
        }

        let mut out = Vec::with_capacity(size);
        for i in 0..size {
            let mut val = ffi::realm_value_t::default();
            let ok = unsafe { ffi::realm_list_get(list, i, &mut val) };
            if !ok {
                return Err(last_realm_error("realm_list_get"));
            }
            if let Some(s) = value_to_string(&val)? {
                out.push(s);
            }
        }
        Ok(out)
    }
}

fn value_to_string(val: &ffi::realm_value_t) -> Result<Option<String>> {
    match val.type_ {
        ffi::realm_value_type_RLM_TYPE_NULL => Ok(None),
        ffi::realm_value_type_RLM_TYPE_STRING => {
            let rs = unsafe { val.__bindgen_anon_1.string };
            if rs.data.is_null() {
                Ok(None)
            } else if rs.size == 0 {
                Ok(Some(String::new()))
            } else {
                let bytes = unsafe { std::slice::from_raw_parts(rs.data as *const u8, rs.size) };
                Ok(Some(String::from_utf8_lossy(bytes).into_owned()))
            }
        }
        other => bail!("Expected STRING value, got Realm type {other}"),
    }
}
