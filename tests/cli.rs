#[cfg(unix)]
#[test]
fn cli_exits_cleanly_when_output_reader_closes() {
    use std::{
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::{Command, Stdio},
    };

    for argument in ["--help", "--version"] {
        let (reader, writer) = UnixStream::pair().unwrap();
        drop(reader);
        let output_fd: OwnedFd = writer.into();
        let output = Command::new(env!("CARGO_BIN_EXE_prscout"))
            .arg(argument)
            .stdout(Stdio::from(output_fd))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert!(output.status.success(), "{argument}: {:?}", output);
        assert!(output.stderr.is_empty(), "{argument}: {:?}", output);
    }
}
