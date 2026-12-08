//! The field guide item (11 "Field guide"): using it opens this mod's GuideME guide at its index page. The pages are
//! files (`assets/sunnyevolution/ae2guide/`); without GuideME the item says so in chat instead.

use super::tr;
use mod_api::*;

pub(crate) const FIELD_GUIDE: &str = "sunnyevolution:field_guide";

struct FieldGuide;

pub(crate) fn register(r: &mut dyn Registrar) {
    let k = r.item_key(FIELD_GUIDE);
    r.item_part(k, FieldGuide);
}

#[mod_api::sunrise_part]
impl ItemPart for FieldGuide {
    /// The guide is a client screen: the client opens it; the server only says the use worked.
    fn use_item(&self, host: HostSide, _event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Client(host) = host else { return Some(InteractionResult::SuccessServer) };
        #[allow(unused_mut)]
        let mut opened = false;
        mod_api::if_installed!(host, guideme, {
            opened = guideme::api::open_page("sunnyevolution", None);
        });
        if !opened {
            let _ = host.chat_line(tr("chat.sunnyevolution.field_guide.no_guideme"));
        }
        Some(InteractionResult::Success)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let _ = event.lines.push((tr("tooltip.sunnyevolution.field_guide"), 0xAAAAAA));
    }
}
