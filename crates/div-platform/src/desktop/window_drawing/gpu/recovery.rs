//! Never base recovery on driver error strings. Only a confirmed lost
//! device merits recreating the surface and replaying this same frame.
#[derive(Default)]
pub(super) struct Recovery {
    replaced: bool,
}

impl Recovery {
    pub(super) fn render<D, T>(
        &mut self,
        device: &mut Option<D>,
        mut create: impl FnMut() -> Result<D, String>,
        mut draw: impl FnMut(&mut D) -> Result<T, String>,
        lost: impl Fn(&mut D) -> bool,
    ) -> Result<T, String> {
        loop {
            if device.is_none() {
                *device = Some(create()?);
            }
            let current = device.as_mut().ok_or("missing graphics device")?;
            match draw(current) {
                Ok(frame) => return Ok(frame),
                Err(e) if !lost(current) => return Err(e),
                Err(e) if self.replaced => return Err(format!("graphics device lost twice ({e})")),
                Err(_) => {
                    self.replaced = true;
                    *device = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_replacement_per_window_even_after_successful_recovery() {
        let mut state = Recovery::default();
        let mut device = Some(1);
        let mut attempts = vec![];
        let frame = state.render(
            &mut device,
            || Ok(2),
            |id| {
                attempts.push(*id);
                if *id == 1 {
                    Err("lost".into())
                } else {
                    Ok(42)
                }
            },
            |_| true,
        );
        assert_eq!(frame, Ok(42));
        assert_eq!(attempts, [1, 2]);
        let error = state
            .render(
                &mut device,
                || panic!("third device"),
                |_| Err::<(), _>("reset".into()),
                |_| true,
            )
            .unwrap_err();
        assert!(error.contains("lost twice"));
    }

    #[test]
    fn startup_and_swapchain_errors_go_straight_to_cpu() {
        for cause in [
            "loader missing",
            "Vulkan 1.0",
            "software adapter",
            "no presentation queue",
        ] {
            let mut state = Recovery::default();
            let result: Result<(), String> = state.render(
                &mut None::<()>,
                || Err(cause.into()),
                |_| panic!("no adapter"),
                |_| false,
            );
            assert_eq!(result.unwrap_err(), cause);
            assert!(!state.replaced);
        }
        for cause in ["unsupported format", "create swapchain", "surface lost"] {
            let mut state = Recovery::default();
            let result: Result<(), String> = state.render(
                &mut Some(()),
                || panic!("unexpected retry"),
                |_| Err(cause.into()),
                |_| false,
            );
            assert_eq!(result.unwrap_err(), cause);
            assert!(!state.replaced);
        }
    }
}
