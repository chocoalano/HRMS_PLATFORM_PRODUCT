fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/tenant");
    println!("cargo::rerun-if-changed=database/schema");
}
