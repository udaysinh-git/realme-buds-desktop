//! Overrides for the standard Buds Air6. Common commands stay in Session::run.
use super::{proto, Cmd, Session};

impl Session {
    pub(super) fn refresh_air6(&mut self) {
        self.send(proto::BATTERY_REQ, &[]);
        self.send(proto::STATUS_REQ, &[]);
        for t in [proto::ANC_TYPE_MODE, proto::ANC_TYPE_CYCLE] {
            self.send(proto::ANC_REQ, &[t, 1]);
        }
        let mut misc = vec![0];
        misc.extend(
            proto::MISC_ALL
                .into_iter()
                .filter(|kind| *kind != proto::MISC_MULTIPOINT),
        );
        misc[0] = (misc.len() - 1) as u8;
        self.send(proto::MISC_REQ, &misc);
        self.begin_eq_read();
        self.send(proto::VOLBOOST_REQ, &[]);
        self.send(proto::BASS_REQ, &[]);
        self.send(proto::TOUCH_REQ, &[0x02, 0x03, 0x01]);
        self.send(proto::FIRMWARE_REQ, &[]);
        self.finish_eq_read();
    }

    fn begin_eq_read(&mut self) {
        {
            let mut state = self.state.lock().unwrap();
            if state.custom_eqs.is_empty() && state.preset_read != proto::PresetRead::Loading {
                state.preset_read = proto::PresetRead::Loading;
                (self.publish)(state.clone());
            }
        }
        self.send(proto::EQ_PRESET_REQ, &[]);
        self.send(proto::EQ_CUSTOM_REQ, &[]);
    }

    fn finish_eq_read(&mut self) {
        if !self.alive || !self.state.lock().unwrap().custom_eqs.is_empty() {
            return;
        }
        // Some buds need a short pause after establishing the control connection.
        std::thread::sleep(std::time::Duration::from_millis(350));
        if self.state.lock().unwrap().custom_eqs.is_empty() {
            self.send(proto::EQ_CUSTOM_REQ, &[]);
        }
        let mut state = self.state.lock().unwrap();
        if self.alive && state.preset_read == proto::PresetRead::Loading {
            state.preset_read = proto::PresetRead::Failed;
            (self.publish)(state.clone());
        }
    }

    /// Return false to use the original command handler.
    pub(super) fn handle_air6(&mut self, cmd: &Cmd) -> bool {
        match *cmd {
            Cmd::SetMisc(proto::MISC_MULTIPOINT, _)
            | Cmd::SetBand(..)
            | Cmd::SetDynamicAudio(_) => {}
            Cmd::RetryEq => {
                self.begin_eq_read();
                self.finish_eq_read();
            }
            Cmd::CheckWear => self.send(proto::STATUS_REQ, &[]),
            Cmd::Fit(start) => {
                if start {
                    self.send(0x0201, &[4]);
                }
                self.send(proto::FIT_TEST, &[start as u8]);
            }
            Cmd::SetBass(v) if (-5..=5).contains(&v) => {
                self.send(proto::BAND_SET, &[0xfb, 5, v as u8]);
                self.send(proto::BASS_REQ, &[]);
            }
            Cmd::SetAnc(mode) => {
                self.send(proto::ANC_SET, &[proto::ANC_TYPE_MODE, 1, mode]);
                self.send(proto::ANC_REQ, &[proto::ANC_TYPE_MODE, 1]);
            }
            Cmd::SetMisc(proto::MISC_DYNAUDIO, on) => {
                self.set_misc(proto::MISC_DYNAUDIO, on);
                self.send(proto::BASS_REQ, &[]);
            }
            Cmd::SetEq(id) => {
                self.send(proto::EQ_PRESET_SET, &[id]);
                self.send(proto::EQ_PRESET_REQ, &[]);
                self.send(proto::BASS_REQ, &[]);
                if matches!(id, 4 | 5)
                    && self.state.lock().unwrap().preset_read == proto::PresetRead::Failed
                {
                    self.send(proto::EQ_CUSTOM_REQ, &[]);
                }
            }
            Cmd::SaveEq(id, ref gains) => {
                let payload = self
                    .state
                    .lock()
                    .unwrap()
                    .custom_eqs
                    .get(&id)
                    .and_then(|(_, raw)| proto::custom_write(raw, Some(gains)));
                if let Some(data) = payload {
                    self.send(proto::EQ_CUSTOM_SET, &data);
                    self.send(proto::EQ_CUSTOM_REQ, &[]);
                    self.send(proto::EQ_PRESET_REQ, &[]);
                    self.send(proto::BASS_REQ, &[]);
                }
            }
            _ => return false,
        }
        true
    }
}
