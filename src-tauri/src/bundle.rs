//! Data files compiled into the app (see `build.rs`): `ROUTES` are the checklists in
//! `data/routes/`, each as (file name without `.json`, file text), sorted by file name.

include!(concat!(env!("OUT_DIR"), "/bundle.rs"));
