#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod app;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod capture;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod input;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod mf;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod notifications;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod text;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod video;

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [] => app::run()?,
        [flag] if flag == "--list" => {
            let _runtime = mf::Runtime::start()?;
            for device in mf::devices()? {
                println!("{}\n  {}", device.name, device.id);
            }
        }
        [flag, id] if flag == "--probe" => probe(id)?,
        _ => return Err("usage: gp4-kvm [--list | --probe DEVICE_PATH]".into()),
    }
    Ok(())
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn probe(id: &str) -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};

    let _runtime = mf::Runtime::start()?;
    let device = mf::devices()?
        .into_iter()
        .find(|device| device.id.eq_ignore_ascii_case(id))
        .ok_or("the requested capture device is absent")?;
    println!("{}", device.name);
    let mut modes = Vec::new();
    let start = Instant::now();
    let session = mf::Session::open(&device.id, None, &mut modes, mf::SpareBuffer::default());
    for mode in modes {
        println!("  {mode}");
    }
    let mut session = session?;
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        if let mf::Poll::Frame(frame) = session.poll(Duration::from_millis(100))? {
            if let Some(native) = &session.native {
                println!("Native: {native}");
            }
            println!("Output: {}", session.output);
            println!(
                "First frame: {:.1} ms, source timestamp {} × 100 ns",
                (frame.received_at - start).as_secs_f64() * 1000.0,
                frame.timestamp_100ns
            );
            return Ok(());
        }
    }
    Err("no video frame received within 6 seconds after opening".into())
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
fn main() {
    eprintln!("GP4 KVM requires Windows x64.");
    std::process::exit(1);
}
