fn attack() {
    use cliffy_protocols::{
        observation::{Observation, ObservationSet, VectorObservation},
        projection::*,
        storage::*,
    };
    use cliffy_test::invariants::Invariant;
    use uuid::Uuid;
    let id = Uuid::nil();
    let c = VectorClock::new();
    let mut c1 = c.clone();
    c1.tick(id);
    let mut c2 = c1.clone();
    c2.tick(id);
    let max = f64::MAX;
    let scalar = GA3::scalar;
    // HEAD adaptation (round-2 triage): `StateDelta::between` returns `Result`.
    let between = |a: &GA3, b: &GA3| StateDelta::between(a, b, c.clone(), c1.clone(), id);
    let compressed = |x| StateDelta::compressed(scalar(x), c.clone(), c1.clone(), id);
    for (x, y) in [
        (0., 2.),
        (1., 2.),
        (1., 1e-20),
        (1e-11, 1e-20),
        (1e-11, 1e-30),
        (1e-10, 1e-30),
        (1e-9, 1e300),
        (1e300, 1.),
        (1e300, 1e-26),
        (1e300, 1e-20),
        (1e300, 1e-24),
        (1.1e308, -8e307),
        (max, -max),
        (-max, max),
        (1e308, -1e308),
        (1., f64::NAN),
    ] {
        let mut a = scalar(x);
        let d = between(&a, &scalar(y));
        let r = d.as_ref().map_err(|e| format!("{e:?}")).and_then(|d| apply_delta(&mut a, d).map_err(|e| format!("{e:?}")));
        let out = a.get(0);
        let alternate = (y / x).ln().exp() * x;
        println!("pair/{x:e}/{y:e} built={:?} {r:?} result={out:?} ulps={} unrestricted={alternate:?} alt_ulps={}",show_built(&d),y.to_bits().abs_diff(out.to_bits()),y.to_bits().abs_diff(alternate.to_bits()));
    }
    for (mut a, b) in [
        (v(1., 0., 0.), v(1e-20, 0.5e-20, 0.)),
        (v(1., 1., 0.), v(1e-20, 2e-20, 0.)),
        (v(1., 1., 0.), v(1., f64::NAN, 2.)),
        (v(1., 1., 0.), v(1e-20, 1e-20, 1e-21)),
    ] {
        let d = between(&a, &b);
        let r = d.as_ref().map_err(|e| format!("{e:?}")).and_then(|d| apply_delta(&mut a, d).map_err(|e| format!("{e:?}")));
        println!(
            "nonparallel {:?} {r:?} target={:?} result={:?}",
            show_built(&d),
            [b.get(1), b.get(2), b.get(4)],
            [a.get(1), a.get(2), a.get(4)]
        );
    }
    for (x, t) in [
        (1e-9, 710.),
        (10., 709.),
        (1e300, -750.),
        (1e300, -745.),
        (1., -1e100),
    ] {
        let mut s = scalar(x);
        let d = compressed(t);
        let r = apply_delta(&mut s, &d);
        println!("direct/{x:e}/{t} {r:?} result={:?}", s.get(0));
    }
    let over = between(&scalar(max), &scalar(-max));
    println!("delta_json max->-max {over:?}");
    let accepted = between(&scalar(1.), &scalar(1e-20));
    let text = serde_json::to_string(accepted.as_ref().expect("1 -> 1e-20 is representable")).unwrap();
    println!(
        "delta_json 1->1e-20 {text} roundtrip={:?}",
        serde_json::from_str::<StateDelta>(&text)
            .map(|_| ())
            .err()
    );
    let alt = between(&scalar(1.), &scalar(1e-20));
    let mut st = scalar(max);
    println!("applyother {:?}", alt.as_ref().map_err(|e| format!("{e:?}")).and_then(|d| apply_delta(&mut st, d).map_err(|e| format!("{e:?}"))));
    let m = Rotor::xy(1e-8);
    let biv = amari_core::Bivector::<3, 0, 0>::from_components(1., 0., 0.);
    for a in [m.angle(), 1e-8] {
        println!(
            "toamari_angle/{a:?} result={:?}",
            amari_core::Rotor::from_bivector(&biv, a).map(|r| r.as_multivector().get(3))
        );
    }
    let mut bat = DeltaBatch::new();
    bat.push(between(&scalar(1.), &scalar(10.)).expect("1 -> 10 is representable"));
    bat.push(compressed(709.));
    let mut state = scalar(1.);
    println!(
        "batch {:?} state={:?}",
        bat.apply_to(&mut state),
        state.get(0)
    );
    let mut st = MemoryStore::new();
    println!(
        "unseeded append={:?} log={} replay={:?}",
        st.append_operation(compressed(709.)),
        st.stats().operation_count,
        st.get_current_state()
    );
    st.save_snapshot(&scalar(10.), &c);
    println!(
        "seeded replay={:?} recover={:?} log={}",
        st.get_current_state(),
        recover_state(&st),
        st.stats().operation_count
    );
    println!(
        "compact {:?} replay={:?} log={}",
        st.compact().map(|s| s.state.get(0)),
        st.get_current_state().map(|x| x.map(|v| v.get(0))),
        st.stats().operation_count
    );
    let mut st = MemoryStore::with_config(MemoryStoreConfig {
        max_operations_before_compact: 1,
        ..Default::default()
    });
    st.save_snapshot(&scalar(10.), &c);
    println!(
        "reject {:?} log={} state={:?}",
        st.append_operation(compressed(709.)),
        st.stats().operation_count,
        st.get_current_state().map(|o| o.map(|g| g.get(0))).unwrap_or(None)
    );
    println!(
        "auto {:?} log={} snap={:?}",
        st.append_operation(between(&scalar(10.), &scalar(12.)).expect("10 -> 12 is representable")),
        st.stats().operation_count,
        st.load_latest_snapshot().map(|s| (s.clock, s.state.get(0)))
    );
    let mut st = MemoryStore::with_config(MemoryStoreConfig {
        max_operations_before_compact: 2,
        ..Default::default()
    });
    let one = between(&scalar(1.), &scalar(2.)).expect("1 -> 2 is representable");
    let two = StateDelta::between(&scalar(2.), &scalar(3.), c1.clone(), c2.clone(), id)
        .expect("2 -> 3 is representable");
    println!("preseed {:?}", st.append_operation(one));
    st.save_snapshot(&scalar(1.), &c);
    println!(
        "after load {:?}",
        st.get_current_state().map(|o| o.map(|g| g.get(0))).unwrap_or(None)
    );
    println!(
        "auto2 {:?} state={:?} log={} clock={:?}",
        st.append_operation(two),
        st.get_current_state().map(|o| o.map(|g| g.get(0))).unwrap_or(None),
        st.stats().operation_count,
        st.load_latest_snapshot().unwrap().clock
    );
    let mut st = MemoryStore::new();
    st.save_snapshot(&scalar(1.), &c);
    let duplicate = between(&scalar(1.), &scalar(2.)).expect("1 -> 2 is representable");
    for _ in 0..2 {
        println!(
            "duplicate {:?} result={:?}",
            st.append_operation(duplicate.clone()),
            st.get_current_state().map(|o| o.map(|g| g.get(0))).unwrap_or(None)
        );
    }
    for (w, x, y) in [
        (0., max, max),
        (1., max, max),
        (-1., max, max),
        (1., 1., 0.),
        (2., 0., 0.),
        (-2., 0., 0.),
        (2., 1., 0.),
        (0.5, 0., 0.),
        (0., 0., 0.),
        (f64::NAN, 1., 0.),
        (0., 1e-200, 0.),
        (0., 1e200, 1e200),
        (1., 5e-9, 0.),
    ] {
        let q = Q { w, x, y, z: 0. };
        let mut set = ObservationSet::new();
        set.insert(Observation::new_rotor(id, 0, q));
        println!(
            "quaternion/{w:?}/{x:?}/{y:?} deg={} typed={:?} consensus={:?}",
            q.is_degenerate(),
            q.to_amari_rotor().as_ref().map(from_amari_rotor),
            rotor_consensus(&set)
        );
        if w == 0. && x == max {
            println!("wire {}", set.to_json_string().unwrap());
        }
    }
    let mut set = ObservationSet::new();
    set.insert(Observation::new_rotor(
        id,
        1,
        Q {
            w: 0.6,
            x: 0.8,
            y: 0.,
            z: 0.,
        },
    ));
    let before = rotor_consensus(&set).unwrap();
    set.insert(Observation::new_rotor(
        id,
        0,
        Q {
            w: 0.,
            x: max,
            y: max,
            z: 0.,
        },
    ));
    let calls = AtomicUsize::new(0);
    let after = rotor_consensus_with_weights(&set, |_| {
        calls.fetch_add(1, Relaxed);
        1.
    })
    .unwrap();
    let qb = |q: Q| [q.w, q.x, q.y, q.z].map(f64::to_bits);
    println!(
        "mixed {:?} {:?} calls={}",
        qb(before),
        qb(after),
        calls.load(Relaxed)
    );
    for weight in [0., f64::NAN, 1e-25, 1., max] {
        println!(
            "weight/{weight:?} result={:?}",
            rotor_consensus_with_weights(&set, |_| weight)
        );
    }
    for value in [f64::NAN, max] {
        let mut set = ObservationSet::new();
        for i in 0..2 {
            set.insert(Observation::new_scalar(id, i, value));
            set.insert(Observation::new_vector(
                id,
                i + 2,
                VectorObservation {
                    x: value,
                    y: 0.,
                    z: 1.,
                },
            ));
        }
        println!(
            "mean/{value:?} scalar={:?} vector={:?} wire={:?}",
            scalar_mean(&set),
            vector_mean(&set),
            set.to_json_string()
        );
    }
    let i = ImpossibleInvariant::new("i", || T::Pass);
    let r = RareInvariant::new("r", 0.1, || T::Pass);
    for k in 0..5 {
        let panic = std::panic::catch_unwind(|| match k {
            0 => {
                i.verify(0);
            }
            1 => {
                i.verify_with_smt(0);
            }
            2 => {
                r.verify_probabilistic(0);
            }
            3 => {
                r.verify_with_smt(0);
            }
            _ => {
                r.export_smt(0);
            }
        })
        .unwrap_err();
        println!("panic/{k} {:?}", panic.downcast_ref::<&str>());
    }
    for (k, n) in [(0, 1), (0, 1000), (1, 1000), (10, 1000)] {
        let count = AtomicUsize::new(0);
        let f = || {
            let ix = count.fetch_add(1, Relaxed);
            if k > 0 && ix % k == 0 {
                T::Fail(GeometricError::new(1., "fail"))
            } else {
                T::Pass
            }
        };
        let (r, verdict) = RareInvariant::new("r", 0.1, f).verify_with_smt(n);
        println!(
            "rare/{k}/{n} calls={} failures={} verified={} confidence={:?} cross={verdict:?}",
            count.swap(0, Relaxed),
            r.failures,
            r.verified,
            r.confidence_level
        );
        let (r, verdict) = ImpossibleInvariant::new("i", f).verify_with_smt(n);
        println!(
            "imp/{k}/{n} calls={} failures={} verified={} cross={verdict:?}",
            count.load(Relaxed),
            r.failures,
            r.verified
        );
    }
    for (x, y) in [(max, max), (1., 1.), (f64::NAN, 1.), (0., f64::INFINITY)] {
        let rot = Rotor::from_axis_angle(x, y, 0., std::f64::consts::PI);
        let got = rot.transform(&v(0., 0., 1.));
        println!(
            "axis/{x:?}/{y:?} norm={:?} e3={:?}",
            rot.as_multivector().coefficient_norm(),
            got.get(4)
        );
    }
    let mut seed = 3u64;
    let mut worst = 0.;
    let mut bad = 0;
    for _ in 0..200000 {
        let a: Vec<f64> = (0..8)
            .map(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                ((seed >> 32) % 100) as f64
            })
            .collect();
        let z = GA3::from_coefficients(a.clone());
        let u = cliffy_core::unit_coefficient_norm(&z).unwrap();
        let n = u.coefficient_norm();
        let err = (n - 1.).abs() / f64::EPSILON;
        if err > 1. {
            bad += 1;
        }
        if err > worst {
            worst = err;
            println!(
                "worst {a:?} norm={n:?} eps={err} distance={}",
                n.to_bits().abs_diff(1f64.to_bits())
            );
        }
    }
    println!("normstress >eps={bad}/200000");
}

// HEAD adaptation (round-2 triage).
#[cfg(feature = "head")]
fn show_built(
    d: &Result<StateDelta, cliffy_protocols::delta::DeltaApplyError>,
) -> Option<(cliffy_protocols::delta::DeltaEncoding, f64)> {
    d.as_ref().ok().map(|d| (d.encoding, d.transform.get(0)))
}
