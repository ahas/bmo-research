//! The pictures a room's document read, kept with the source they came from.

use super::*;

#[tokio::test]
async fn a_room_s_document_keeps_the_pictures_it_read_and_names_their_source() {
  let (ground, _base, client) = served().await;
  let png = b"\x89PNG\r\n\x1a\nscreen".to_vec();
  ground
    .world
    .lock()
    .unwrap()
    .pictures
    .insert("https://example.org/screen.png".into(), ("image/png".into(), png.clone()));
  let result = "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\n\
                VERDICT:\nRun 1 answered.\n\nSECTION: The screen\n\n\
                IMAGE: https://example.org/screen.png :: the settings screen\n\n\
                SOURCE [1]: https://example.org/page :: the product page\n\n\
                UNCONFIRMED:\n1. Nothing.\n";
  ground.world.lock().unwrap().raw.insert(1, result.into());
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();

  let run = closed(&ground, 1).await;
  assert_eq!((run.outcome.as_deref(), run.document_id), (Some("answered"), Some(901)));
  let filed = ground.run_documents();
  let body = filed[0]["body"].as_str().unwrap();
  assert!(
    body.contains("![the settings screen — Source: the product page](picture-01.png)"),
    "{body}"
  );

  let attached: Vec<_> = ground
    .world
    .lock()
    .unwrap()
    .attachments
    .iter()
    .filter(|one| one.document == 901 && one.name.starts_with("picture"))
    .map(|one| (one.name.clone(), one.media_type.clone(), one.bytes.clone()))
    .collect();
  assert_eq!(attached, [("picture-01.png".to_string(), "image/png".to_string(), png)]);

  let calls: Vec<Value> = ground
    .asked_path("tool-host", "POST", "/tool-calls")
    .into_iter()
    .map(|ask| ask.body)
    .collect();
  let picture = calls
    .iter()
    .find(|call| call["namespace"] == "explorer" && call["name"] == "fetch_raster")
    .expect("the picture is read through explorer");
  assert_eq!(picture["input"]["address"], "https://example.org/screen.png");
  assert_eq!(picture["input"]["pacing"], "research:1");
}

#[tokio::test]
async fn a_marked_picture_s_figure_names_the_kept_file_and_the_address_where_the_archive_refuses_it() {
  for refused in [false, true] {
    let (ground, _base, client) = served().await;
    {
      let mut world = ground.world.lock().unwrap();
      world
        .pictures
        .insert("https://example.org/screen.png".into(), ("image/png".into(), b"screen".to_vec()));
      if refused {
        // A file already kept under the picture's name makes the archive refuse it.
        world.attachments.push(support::Attached {
          document: 901,
          id: 1,
          name: "picture-01.png".into(),
          media_type: "image/png".into(),
          role: None,
          bytes: Vec::new(),
        });
      }
      world.raw.insert(
        1,
        "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\nVERDICT:\nRun 1 \
         answered.\n\nSECTION: The screen\n\nIMAGE: https://example.org/screen.png :: the settings screen\n\
         MARK: 0.2 0.8 :: the switch\nSOURCE [1]: https://example.org/page :: the product page\n\n\
         UNCONFIRMED:\n1. Nothing.\n"
          .into(),
      );
    }
    client
      .ask_research(&ResearchRunAsk {
        key: "search".into(),
        query: "Which engine serves Thing-7B fastest?".into(),
        room_id: Some(5),
        ..ResearchRunAsk::default()
      })
      .await
      .unwrap();
    closed(&ground, 1).await;

    let body = match refused {
      false => ground.run_documents()[0]["body"].clone(),
      true => ground.asked_path("artifact", "PATCH", "/documents/901")[0].body["body"].clone(),
    };
    let image = match refused {
      false => "\"image\":\"picture-01.png\"",
      true => "\"image\":\"https://example.org/screen.png\"",
    };
    let body = body.as_str().unwrap();
    assert!(body.contains("```figure\n") && body.contains(image), "{body}");
  }
}

#[tokio::test]
async fn a_picture_with_no_source_entry_is_left_out_and_nothing_is_fetched() {
  let (ground, _base, client) = served().await;
  ground
    .world
    .lock()
    .unwrap()
    .pictures
    .insert("https://example.org/screen.png".into(), ("image/png".into(), b"screen".to_vec()));
  let result = "ANSWERED: yes :: the run\nTITLE: Research 1\nTOPIC: What run 1 found\n\n\
                VERDICT:\nRun 1 answered.\n\nSECTION: The screen\n\n\
                IMAGE: https://example.org/screen.png :: the settings screen\n\n\
                UNCONFIRMED:\n1. Nothing.\n";
  ground.world.lock().unwrap().raw.insert(1, result.into());
  client
    .ask_research(&ResearchRunAsk {
      key: "search".into(),
      query: "Which engine serves Thing-7B fastest?".into(),
      room_id: Some(5),
      ..ResearchRunAsk::default()
    })
    .await
    .unwrap();
  closed(&ground, 1).await;

  let filed = ground.run_documents();
  let body = filed[0]["body"].as_str().unwrap();
  assert!(!body.contains("picture-01"), "the picture is left out: {body}");
  assert!(
    ground
      .world
      .lock()
      .unwrap()
      .attachments
      .iter()
      .all(|one| !one.name.starts_with("picture"))
  );
  let calls = ground.asked_path("tool-host", "POST", "/tool-calls");
  assert!(
    calls.iter().all(|ask| ask.body["name"] != "fetch_raster"),
    "nobody fetches a picture the report does not source"
  );
}
