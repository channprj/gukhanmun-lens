//! Hanja in a form that the dictionaries of gukhanmun do not have.

/// Pairs of a form that they do not have and the one that they do. The recognizer gives the first for much that is written
/// in the second: always for 旣 and 鄕, and often for 擧, 査 and 顔.
const PAIRS: &str = "\
    争爭併倂俩倆倶俱倹儉偷偸兹玆写寫冨富剎刹剏創剰剩励勵労勞劵券勋勛勑勅卤鹵厕厠厢廂厰廠吞呑哑啞啟啓\
    喻喩嘘噓噛嚙嚢囊囲圍圧壓堕墮填塡増增墙墻壊壞壌壤声聲売賣壷壺奥奧奨奬寝寢専專尚尙尭堯屏屛巻卷帮幇\
    帰歸廄廐応應恋戀悩惱惨慘慎愼憇憩懐懷懒懶戯戱払拂抜拔拠據拡擴挙擧挿揷捜搜掲揭掻搔揹背摂攝撃擊攜携\
    敛斂斵斲既旣昼晝暁曉暂暫曽曾朵朶枢樞枴拐查査柺拐桜櫻桟棧桧檜検檢概槪榆楡槙槇櫺欞欧歐欵款歓歡歴歷\
    殡殯殴毆殻殼污汚沢澤浅淺涙淚涛濤涨漲渉涉渋澁渓溪湼涅溉漑溼濕滚滾滝瀧潄漱澀澁濒瀕瀬瀨焔焰焕煥焼燒\
    燄焰犠犧猟獵献獻獣獸瑶瑤畳疊痩瘦癫癲発發皙晳盗盜砕碎礮砲祷禱稲稻穏穩穨頹筛篩筯箸粋粹粛肅糉粽紥紮\
    綑捆継繼緒緖縄繩繋繫繍繡缽鉢罈罎翘翹臈臘臯皋舉擧芲花荅答莱萊蔵藏蕴蘊薮藪藴蘊蘓蘇虵蛇蛍螢蜖蛔蝋蠟\
    衂衄袵衽覧覽誉譽読讀譲讓賎賤贿賄赔賠践踐躯軀躲躱転轉軽輕迩邇逊遜逓遞遅遲遥遙鄉鄕酔醉醤醬醸釀鋳鑄\
    鏽銹锚錨闘鬪隠隱頚頸頬頰頴穎顏顔顛顚飘飄飲飮餵餧饿餓駆驅駡罵験驗騨驒髪髮鳄鰐鴎鷗鶏鷄鹏鵬麦麥麹麴\
    麺麵黙默\
";

/// Writes each hanja of `text` in the form that the dictionaries have.
pub fn write_as_usual(text: &mut [char]) {
    let mut pairs = PAIRS.chars();
    while let (Some(variant), Some(usual)) = (pairs.next(), pairs.next()) {
        text.iter_mut()
            .filter(|c| **c == variant)
            .for_each(|c| *c = usual);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Converter, PROGRAM, READINGS};

    #[test]
    fn reads_every_variant() {
        let mut converter = Converter::new(PROGRAM, READINGS).unwrap();
        let mut hangul = |text: &str| converter.spans(text).unwrap().pop().map(|span| span.hangul);
        for (variant, usual) in [
            ("選舉", "선거"),
            ("既得權", "기득권"),
            ("故鄉", "고향"),
            ("審查", "심사"),
        ] {
            assert_eq!(hangul(variant).as_deref(), Some(usual));
        }
        let unread: String = PAIRS
            .chars()
            .filter(|c| hangul(&c.to_string()).is_none())
            .collect();
        assert_eq!(unread, "");
    }
}
