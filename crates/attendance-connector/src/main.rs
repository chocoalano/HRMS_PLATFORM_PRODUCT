use std::path::PathBuf;
use std::process::ExitCode;

use attendance_connector::buffer::Buffer;
use attendance_connector::config::Config;
use attendance_connector::send::{self, Outcome};
use attendance_connector::{Result, agent, source};

const USAGE: &str = "attendance-connector [--config connector.toml] <perintah>

  run     baca dan kirim terus-menerus (untuk layanan latar belakang)
  once    baca dan kirim sekali lalu selesai
  status  jumlah absen yang menunggu, terkirim, dan ditolak
  retry   coba lagi semua yang ditolak";

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().with_target(false).init();
    match command().await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn command() -> Result<ExitCode> {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut path = PathBuf::from("connector.toml");
    if let Some(at) = arguments.iter().position(|one| one == "--config") {
        if at + 1 >= arguments.len() {
            return Err("--config perlu nama berkas".into());
        }
        path = PathBuf::from(arguments.remove(at + 1));
        arguments.remove(at);
    }
    let [command] = arguments.as_slice() else {
        println!("{USAGE}");
        return Ok(ExitCode::from(2));
    };
    let config = Config::load(&path)?;
    let buffer = Buffer::open(&config.buffer).await?;
    if config.server.starts_with("http://") && !config.server.contains("//localhost") {
        tracing::warn!("server memakai HTTP biasa: PIN dan jam absen terbaca di jaringan");
    }

    match command.as_str() {
        "run" => agent::run(&config, &buffer).await?,
        "once" => {
            let added = source::collect(&config, &buffer).await?;
            println!("{added} absen baru dibaca.");
            match agent::deliver(&send::client()?, &config, &buffer).await? {
                Ok(delivered) => println!("{delivered} absen terkirim."),
                Err(Outcome::Refused(why) | Outcome::Unreachable(why)) => {
                    eprintln!("Belum terkirim: {why}");
                    return Ok(ExitCode::FAILURE);
                }
                Err(Outcome::Taken(_)) => {}
            }
        }
        "status" => {
            let counts = buffer.counts().await?;
            println!(
                "menunggu {}, terkirim {}, ditolak {}",
                counts.pending, counts.sent, counts.rejected
            );
            for (reason, number) in buffer.reasons().await? {
                println!("  {number} × {reason}");
            }
        }
        "retry" => println!("{} absen akan dicoba lagi.", buffer.retry_rejected().await?),
        _ => {
            println!("{USAGE}");
            return Ok(ExitCode::from(2));
        }
    }

    Ok(ExitCode::SUCCESS)
}
