//! Explicit local acceptance probe: malformed frames to the installed service.
//! Does not configure/start/stop the motor. Run only for an authorized local test.
#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::Duration;
    use taira_protocol::{call, read_frame, write_frame, Command, Response, MAX_FRAME, VERSION};
    use tokio::io::AsyncWriteExt;

    let before = call(Command::Status).await?;
    assert!(before.error.is_none());
    let malformed: Vec<Vec<u8>> = vec![
        0u32.to_le_bytes().to_vec(),
        ((MAX_FRAME + 1) as u32).to_le_bytes().to_vec(),
        [100u32.to_le_bytes().as_slice(), b"{"].concat(),
        frame(br#"{"version":2,"command":{"type":"shell","value":"cmd"}}"#),
        frame(br#"{"version":2,"version":2,"command":{"type":"start"}}"#),
        frame(br#"{"version":2,"command":{"type":"status"},"dllPath":"evil"}"#),
    ];
    for (index, bytes) in malformed.iter().enumerate() {
        let mut pipe = connect().await?;
        pipe.write_all(bytes).await?;
        let result = tokio::time::timeout(Duration::from_secs(5), read_frame(&mut pipe)).await?;
        assert!(
            result.is_err(),
            "malformed frame {index} received a response"
        );
        drop(pipe);
        let after = call(Command::Status).await?;
        assert!(after.error.is_none());
        assert_eq!(before.snapshot.settings, after.snapshot.settings);
        assert_eq!(before.snapshot.phase, after.snapshot.phase);
        println!("PASS: malformed frame {index} rejected; service recovered unchanged");
    }
    let mut pipe = connect().await?;
    let bytes = serde_json::to_vec(&taira_protocol::Request {
        version: VERSION + 1,
        command: Command::Start,
    })?;
    write_frame(&mut pipe, &bytes).await?;
    let bytes = tokio::time::timeout(Duration::from_secs(5), read_frame(&mut pipe)).await??;
    let response: Response = serde_json::from_slice(&bytes)?;
    assert!(response.error.is_some());
    assert_eq!(before.snapshot.phase, response.snapshot.phase);
    assert_eq!(before.snapshot.settings, response.snapshot.settings);
    pipe.write_u8(1).await?;
    println!("PASS: incompatible Start rejected without mutation");
    Ok(())
}

#[cfg(windows)]
async fn connect() -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use std::time::Duration;
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match taira_protocol::open_local_pipe(taira_protocol::PIPE_NAME) {
                Err(error) if error.raw_os_error() == Some(231) => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                result => return result,
            }
        }
    })
    .await
    .map_err(std::io::Error::other)?
}

#[cfg(windows)]
fn frame(bytes: &[u8]) -> Vec<u8> {
    [(bytes.len() as u32).to_le_bytes().as_slice(), bytes].concat()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
}
