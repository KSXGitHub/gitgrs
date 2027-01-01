use super::{scroll_axes, valuators};
use crate::scroll::{Direction, ScrollAxis};
use pretty_assertions::assert_eq;
use x11rb::protocol::xinput::{
    DeviceClass, DeviceClassData, DeviceClassDataScroll, DeviceClassDataValuator, Fp3232,
    MotionEvent, ScrollFlags, ScrollType, ValuatorMode,
};

const HALF: u32 = 1 << 31;

fn fixed(integral: i32, frac: u32) -> Fp3232 {
    Fp3232 { integral, frac }
}

fn class(data: DeviceClassData) -> DeviceClass {
    DeviceClass {
        len: 0,
        sourceid: 2,
        data,
    }
}

fn valuator(number: u16, value: Fp3232) -> DeviceClass {
    class(DeviceClassData::Valuator(DeviceClassDataValuator {
        number,
        label: 0,
        min: fixed(0, 0),
        max: fixed(0, 0),
        value,
        resolution: 1,
        mode: ValuatorMode::RELATIVE,
    }))
}

fn scroll(number: u16, scroll_type: ScrollType, increment: Fp3232) -> DeviceClass {
    class(DeviceClassData::Scroll(DeviceClassDataScroll {
        number,
        scroll_type,
        flags: ScrollFlags::default(),
        increment,
    }))
}

#[test]
fn a_scrolling_valuator_is_found_with_its_value() {
    let classes = [
        valuator(0, fixed(640, 0)),
        valuator(3, fixed(-120, HALF)),
        scroll(3, ScrollType::VERTICAL, fixed(15, HALF)),
        scroll(2, ScrollType::HORIZONTAL, fixed(-1, 0)),
    ];
    let vertical = ScrollAxis {
        number: 3,
        direction: Direction::Vertical,
        increment: 15.5,
        value: Some(-119.5),
    };
    let horizontal = ScrollAxis {
        number: 2,
        direction: Direction::Horizontal,
        increment: -1.0,
        value: None,
    };
    assert_eq!(scroll_axes(&classes), [vertical, horizontal]);
}

#[test]
fn values_belong_to_the_bits_of_the_mask_in_order() {
    let motion = MotionEvent {
        valuator_mask: vec![0b1010, 1],
        axisvalues: vec![fixed(1, 0), fixed(2, 0), fixed(3, HALF)],
        ..MotionEvent::default()
    };
    let values: Vec<_> = valuators(&motion).collect();
    assert_eq!(values, [(1, 1.0), (3, 2.0), (32, 3.5)]);
}
