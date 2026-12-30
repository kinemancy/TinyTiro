//! Raw declarations for the pinned tinyasr C ABI (c-api 10) and shared join.
#![allow(dead_code)]

use std::os::raw::{c_char, c_float, c_int, c_void};

#[repr(C)]
pub struct TinyAsrModels {
    _private: [u8; 0],
}
#[repr(C)]
pub struct TinyAsrFile {
    _private: [u8; 0],
}
#[repr(C)]
pub struct TinyAsrSession {
    _private: [u8; 0],
}
#[repr(C)]
pub struct TinylidModel {
    _private: [u8; 0],
}

pub type TinyasrTask = extern "C" fn(*mut c_void, usize);

extern "C" {
    pub fn tinyasr_version() -> u32;
    pub fn tinyasr_load(
        asr: *const u8,
        asr_len: usize,
        vad: *const u8,
        vad_len: usize,
        err: *mut c_char,
        err_len: usize,
    ) -> *mut TinyAsrModels;
    pub fn tinyasr_load_file(
        asr_path: *const c_char,
        vad_path: *const c_char,
        err: *mut c_char,
        err_len: usize,
    ) -> *mut TinyAsrModels;
    pub fn tinyasr_set_para_file(
        m: *mut TinyAsrModels,
        para_path: *const c_char,
        err: *mut c_char,
        err_len: usize,
    ) -> c_int;
    pub fn tinyasr_free(m: *mut TinyAsrModels);
    pub fn tinyasr_lang_count(m: *const TinyAsrModels) -> u32;
    pub fn tinyasr_lang(m: *const TinyAsrModels, i: u32) -> *const c_char;
    pub fn tinyasr_set_threads(m: *mut TinyAsrModels, threads: u32);

    pub fn tinyasr_file_new(
        m: *const TinyAsrModels,
        lang: *const c_char,
        beam: u32,
        err: *mut c_char,
        err_len: usize,
    ) -> *mut TinyAsrFile;
    pub fn tinyasr_file_push(f: *mut TinyAsrFile, pcm: *const c_float, n: usize);
    pub fn tinyasr_file_finish(f: *mut TinyAsrFile);
    pub fn tinyasr_file_next(f: *mut TinyAsrFile) -> *const c_char;
    pub fn tinyasr_file_free(f: *mut TinyAsrFile);

    pub fn tinylid_load(model: *const u8, len: usize) -> *mut TinylidModel;
    pub fn tinylid_free(m: *mut TinylidModel);
    pub fn tinylid_num_languages(m: *const TinylidModel) -> u32;
    pub fn tinylid_language(m: *const TinylidModel, i: u32) -> *const c_char;
    pub fn tinylid_predict(
        m: *const TinylidModel,
        audio: *const c_float,
        n: usize,
        sample_rate: u32,
        exact: c_int,
        probs_out: *mut c_float,
    ) -> i32;
    pub fn tinylid_predict_parallel(
        m: *const TinylidModel,
        audio: *const c_float,
        n: usize,
        sample_rate: u32,
        exact: c_int,
        probs_out: *mut c_float,
    ) -> i32;
    pub fn tinylid_set_threads(m: *mut TinylidModel, threads: u32);
    pub fn tinylid_restrict(
        m: *const TinylidModel,
        probs: *const c_float,
        langs: *const c_char,
        out: *mut c_float,
    ) -> i32;
    pub fn tinylid_set_vad(m: *mut TinylidModel, vad: *const u8, len: usize) -> i32;
    pub fn tinylid_speech(
        m: *const TinylidModel,
        audio: *const c_float,
        n: usize,
        out: *mut c_float,
    ) -> i64;
    pub fn tinylid_detect(
        m: *const TinylidModel,
        audio: *const c_float,
        n: usize,
        candidates: *const c_char,
        lang_out: *mut c_char,
        lang_len: usize,
        p_out: *mut c_float,
    ) -> i32;

    pub fn tinytiro_join_words_json(
        json: *const c_char,
        json_len: usize,
        out_len: *mut usize,
        err: *mut c_char,
        err_len: usize,
    ) -> *mut c_char;
    pub fn tinytiro_free(ptr: *mut c_void);
}

pub unsafe fn cstr_to_string(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
}
