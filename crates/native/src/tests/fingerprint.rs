#[test]
fn matches_reference_at_size_boundaries() {
    for (len, expected) in [
        (0, 0x2d06800538d394c2),
        (1, 0xc44bdff4074eecdb),
        (3, 0x5f4299fc161c9cbb),
        (4, 0x60dab036a58211f2),
        (8, 0x3a1c2d7c85af88f8),
        (9, 0xe9612598145bb9dc),
        (16, 0x8355e3a6f61770db),
        (17, 0x9ef341a99de37328),
        (32, 0x3523581fe96e4c05),
        (33, 0xe68c56ba88991e58),
        (64, 0x6187eb9089b0ed55),
        (65, 0x6928c76ce90422d0),
        (96, 0x278a3e12ea046dfb),
        (97, 0xe7220282dc4e14f4),
        (128, 0x85c6174c7ff4c46b),
        (129, 0xec7642b431ba3e5a),
        (160, 0x5bea9075ec9401b8),
        (239, 0x972b14e3c46f214b),
        (240, 0x375a384d957fe865),
        (241, 0x02e8cd95421c6d02),
        (1024, 0xe5d78bafa45b2aa5),
        (1025, 0xe95c42288f28186e),
        (2049, 0x6c9600c0e506e2ae),
    ] {
        let bytes = (0..len).map(|i| (i % 251) as u8).collect::<Vec<_>>();
        assert_eq!(super::hash(&bytes), expected, "{len} bytes");
    }
}
