fn main(){
 println!("cargo:rerun-if-changed=native/google.c");
 let mut c=cc::Build::new();
 if let Some(dir)=std::env::var_os("ORBITA_NATIVE_INCLUDE"){c.include(dir);}
 if let Ok(dir)=std::env::var("ORBITA_NATIVE_LIB"){println!("cargo:rustc-link-search=native={dir}");}
 c.file("native/google.c").compile("orbita_google");
 let prefix=if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("windows"){"lib"}else{""};
 println!("cargo:rustc-link-lib={prefix}curl");println!("cargo:rustc-link-lib={prefix}crypto");
}
