use preset_image::*;

/// A 37 × 21 image: an odd size, across more than one 16-line block.
const W: u32 = 37;
const H: u32 = 21;
const N: usize = (W * H) as usize;

fn ramp(scale: f32) -> Vec<f32> {
    (0..N).map(|i| i as f32 / (N - 1) as f32 * scale).collect()
}

fn image(channels: Vec<Channel>) -> Image {
    Image {
        width: W,
        height: H,
        channels,
    }
}

fn rgba() -> Vec<u8> {
    (0..N)
        .flat_map(|i| {
            [
                (i * 7 % 256) as u8,
                (i * 3 % 256) as u8,
                (i % 256) as u8,
                255,
            ]
        })
        .collect()
}

fn full() -> Image {
    let mut channels = picture_channels(&rgba()).unwrap();
    channels.push(Channel::new(MASK, ramp(1.0)));
    channels.push(Channel::new(group_mask("left arm"), ramp(0.5)));
    channels.push(Channel::new(DEPTH, ramp(1.0)));
    image(channels)
}

#[test]
fn names_and_bit_depths() {
    let info = info(&write(&full()).unwrap()).unwrap();
    assert_eq!((info.width, info.height), (W, H));
    let got: Vec<_> = info
        .channels
        .iter()
        .map(|c| (c.name.as_str(), c.sample))
        .collect();
    assert_eq!(
        got,
        [
            ("A", Sample::Half),
            ("B", Sample::Half),
            ("G", Sample::Half),
            ("R", Sample::Half),
            ("depth", Sample::Float),
            ("mask", Sample::Half),
            ("mask.left arm", Sample::Half),
        ]
    );
}

#[test]
fn float_is_exact_and_half_holds_8_bits() {
    let fine: Vec<f32> = (0..N).map(|i| (i as f32 * 0.618_034).fract()).collect();
    let eight: Vec<f32> = (0..N).map(|i| (i % 256) as f32 / 255.0).collect();
    let bytes = write(&image(vec![
        Channel::new(DEPTH, fine.clone()),
        Channel::new(MASK, eight),
    ]))
    .unwrap();
    assert_eq!(read_channel(&bytes, DEPTH).unwrap(), fine);
    let mask = read_channel(&bytes, MASK).unwrap();
    for (i, v) in mask.iter().enumerate() {
        assert_eq!((v * 255.0).round() as usize, i % 256);
    }
}

#[test]
fn unknown_channels_are_listed_and_read() {
    let z: Vec<f32> = (0..N).map(|i| i as f32 * 1234.5).collect();
    let bytes = write(&image(vec![
        Channel::new("Z", z.clone()),
        Channel::new("beauty.R", ramp(3.0)),
        Channel::new("mask.Māori 渦", ramp(1.0)),
    ]))
    .unwrap();
    let all = read(&bytes).unwrap();
    assert_eq!(all.channels.len(), 3);
    assert_eq!(all.channel("Z"), Some(z.as_slice()));
    assert_eq!(all.channel("beauty.R"), Some(ramp(3.0).as_slice()));
    assert!(all.channel("mask.Māori 渦").is_some());
    assert!(matches!(
        read_channel(&bytes, "nope"),
        Err(Error::NoChannel(_))
    ));
}

#[test]
fn every_8_bit_colour_and_alpha_comes_back() {
    let rgba: Vec<u8> = (0..=255u8)
        .flat_map(|a| (0..=255u8).flat_map(move |v| [v, 255 - v, v, a]))
        .collect();
    let bytes = write(&Image {
        width: 256,
        height: 256,
        channels: picture_channels(&rgba).unwrap(),
    })
    .unwrap();
    let back = read_picture(&bytes).unwrap().unwrap();
    for (was, is) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(back.pixels.as_chunks::<4>().0)
    {
        if was[3] == 0 {
            assert_eq!(*is, [0, 0, 0, 0]);
        } else {
            assert_eq!(was, is);
        }
    }
}

#[test]
fn colour_is_linear_and_premultiplied() {
    let channels = picture_channels(&[188, 188, 188, 128]).unwrap();
    let linear = 0.502_886_5; // sRGB 188
    assert!((channels[0].samples[0] - linear * 128.0 / 255.0).abs() < 1e-5);
}

#[test]
fn no_picture() {
    let bytes = write(&image(vec![Channel::new(MASK, ramp(1.0))])).unwrap();
    assert_eq!(read_picture(&bytes).unwrap(), None);
}

#[test]
fn thumbnail_source_and_size() {
    let t = thumbnail(&write(&full()).unwrap(), 10).unwrap();
    assert_eq!((t.width, t.height), (10, 6));
    assert_eq!(t.pixels.len(), 10 * 6 * 4);

    let flat = |name: &str, v: f32| Channel::new(name, vec![v; N]);
    let grey = |channels| {
        let t = thumbnail(&write(&image(channels)).unwrap(), 8).unwrap();
        assert_eq!((t.width, t.height), (8, 5));
        assert!(t
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p == &t.pixels[..4]));
        t.pixels[..4].to_vec()
    };
    let mut red = picture_channels(&[200, 0, 0, 255].repeat(N)).unwrap();
    red.push(flat(MASK, 0.2));
    assert_eq!(grey(red), [200, 0, 0, 255]);
    assert_eq!(
        grey(vec![flat(MASK, 0.2), flat(DEPTH, 0.6)]),
        [51, 51, 51, 255]
    );
    assert_eq!(grey(vec![flat(DEPTH, 0.6)]), [153, 153, 153, 255]);

    // Never enlarged.
    let small = thumbnail(&write(&full()).unwrap(), 512).unwrap();
    assert_eq!((small.width, small.height), (W, H));

    let other = write(&image(vec![flat("Z", 1.0)])).unwrap();
    assert!(matches!(thumbnail(&other, 8), Err(Error::NothingToShow)));
}

#[test]
fn bad_input_to_write() {
    let bad = |channels| matches!(write(&image(channels)), Err(Error::Invalid(_)));
    assert!(bad(vec![]));
    assert!(bad(vec![Channel::new(MASK, vec![0.0; 3])]));
    assert!(bad(vec![Channel::new("", ramp(1.0))]));
    assert!(bad(vec![
        Channel::new(MASK, ramp(1.0)),
        Channel::new(MASK, ramp(1.0))
    ]));
}

/// Every reader, on bytes that may be anything. An error is fine, a panic isn't.
fn poke(bytes: &[u8]) {
    let _ = info(bytes);
    let _ = read(bytes);
    let _ = read_picture(bytes);
    let _ = thumbnail(bytes, 8);
}

#[test]
fn garbage_and_truncated() {
    assert!(matches!(info(b""), Err(Error::Damaged(_))));
    assert!(matches!(read(b"definitely a PNG"), Err(Error::Damaged(_))));
    let bytes = write(&full()).unwrap();
    for len in (0..bytes.len()).step_by(7).chain([bytes.len() - 1]) {
        assert!(read(&bytes[..len]).is_err(), "cut at {len}");
        poke(&bytes[..len]);
    }
}

#[test]
fn corrupted_bytes_never_panic() {
    let bytes = write(&full()).unwrap();
    for i in 0..bytes.len().min(1500) {
        for value in [0x00, 0x7f, 0xff, bytes[i] ^ 1] {
            let mut bad = bytes.clone();
            bad[i] = value;
            poke(&bad);
        }
    }
}

#[test]
fn oversized_header() {
    let mut bytes = write(&full()).unwrap();
    // `dataWindow`: name, type "box2i", size 16, then xMin, yMin, xMax, yMax.
    let key = b"dataWindow\0box2i\0\x10\0\0\0";
    let at = bytes.windows(key.len()).position(|w| w == key).unwrap() + key.len();
    for (offset, value) in [(8, 999_999i32), (12, 999_999)] {
        bytes[at + offset..at + offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    assert!(matches!(info(&bytes), Err(Error::TooLarge(_))));
    assert!(matches!(read(&bytes), Err(Error::TooLarge(_))));
    assert!(matches!(thumbnail(&bytes, 8), Err(Error::TooLarge(_))));
}

/// A file as another program might write it, made with `exr` itself.
fn foreign(compression: exr::prelude::Compression, parts: usize) -> Vec<u8> {
    use exr::prelude::*;
    let layer = |name: &str| {
        let samples = |v: f32| FlatSamples::F32(vec![v; N]);
        Layer::new(
            (W as usize, H as usize),
            LayerAttributes::named(name),
            Encoding {
                compression,
                ..Encoding::FAST_LOSSLESS
            },
            AnyChannels::sort(
                [
                    AnyChannel::new("R", samples(1.0)),
                    AnyChannel::new("G", samples(0.0)),
                    AnyChannel::new("B", samples(0.0)),
                    AnyChannel::new("beauty.R", samples(2.0)),
                    AnyChannel::new("id", FlatSamples::U32(vec![7; N])),
                ]
                .into_iter()
                .collect(),
            ),
        )
    };
    let layers: Layers<_> = ["one", "two"][..parts]
        .iter()
        .map(|name| layer(name))
        .collect();
    let image = exr::prelude::Image::from_layers(
        ImageAttributes::new(IntegerBounds::from_dimensions((W as usize, H as usize))),
        layers,
    );
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write().to_buffered(&mut bytes).unwrap();
    bytes.into_inner()
}

#[test]
fn files_from_other_programs() {
    use exr::prelude::Compression::*;
    for compression in [Uncompressed, RLE, ZIP1, ZIP16, PIZ] {
        let bytes = foreign(compression, 1);
        let all = read(&bytes).unwrap();
        assert_eq!(all.channel("beauty.R").unwrap()[N - 1], 2.0);
        assert_eq!(all.channel("id").unwrap()[0], 7.0);
        // No `A` is opaque.
        let picture = read_picture(&bytes).unwrap().unwrap();
        assert_eq!(picture.pixels[..4], [255, 0, 0, 255]);
    }
    assert!(matches!(
        read(&foreign(ZIP16, 2)),
        Err(Error::Unsupported(_))
    ));
}

#[test]
fn subsampled_channels_are_refused() {
    let mut bytes = write(&image(vec![Channel::new(MASK, ramp(1.0))])).unwrap();
    // A channel list entry: name, type, pLinear and padding, x and y sampling.
    let key = b"mask\0";
    let at = bytes.windows(key.len()).position(|w| w == key).unwrap() + key.len();
    bytes[at + 8..at + 12].copy_from_slice(&2i32.to_le_bytes());
    assert!(info(&bytes).is_err());
    poke(&bytes);
}
