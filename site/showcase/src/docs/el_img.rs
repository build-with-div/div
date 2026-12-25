use div::prelude::*;
use div::Image;

const LANDSCAPE: &[u8] = include_bytes!("../../assets/landscape.png");

pub fn example() -> ViewNode {
    let landscape = Image::from_bytes(LANDSCAPE).expect("a PNG file");
    view! {
        <figure style:margin="0" style:font-size="13px" style:color="#71717a">
            <img src={landscape} alt="Green hills under a yellow sun" style:border-radius="10px" />
            <figcaption>"landscape.png, 240 × 150"</figcaption>
        </figure>
    }
}
