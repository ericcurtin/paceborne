// SPDX-License-Identifier: Apache-2.0
//! What a laboratory value is, in a sentence or two. No word about what somebody's own value means:
//! that depends on the laboratory, the person and the reason for the test.

/// Parts of names in lower case, the more special ones first, and the text.
const ABOUT: [(&[&str], &str); 38] = [
    (&["hba1c", "a1c", "glycated h", "glycohem", "glycohaem"], "The share of the red blood pigment that sugar has bound to. It follows the blood sugar of about the last three months."),
    (&["non-hdl", "non hdl"], "All cholesterol apart from the HDL part."),
    (&["ldl"], "The part of the cholesterol that is carried from the liver to the body. Too much of it over years can settle in the walls of the vessels."),
    (&["hdl"], "The part of the cholesterol that is carried back to the liver."),
    (&["triglycer"], "Fats in the blood. They rise after a meal, so it matters whether the blood was taken before breakfast."),
    (&["cholesterol"], "All cholesterol together. Its parts, LDL and HDL, say more than the sum."),
    (&["ferritin"], "The protein that stores iron. It also rises with an inflammation, even when little iron is stored."),
    (&["transferrin", "iron binding", "iron-binding"], "The protein that carries iron in the blood. How much of it is loaded shows how much iron is on the way."),
    (&[" iron "], "Iron in the blood at that moment. It changes a lot within a day, so it is read together with ferritin."),
    (&[" mchc", " mch ", " mcv"], "Size and content of the red blood cells. It helps to tell the reasons of an anaemia apart."),
    (&["haematocrit", "hematocrit"], "The share of the blood that is made of red cells. It also changes with how much you drank."),
    (&["haemoglobin", "hemoglobin"], "The red pigment that carries oxygen. Months at altitude and training change it as well."),
    (&["reticulocyte"], "Young red blood cells. They show how much new blood is being made."),
    (&["erythrocyte sed", "sedimentation"], "How fast the red cells sink in a tube. A slow and general sign of inflammation."),
    (&["erythrocyte", "red blood cell"], "The number of red blood cells, which carry oxygen."),
    (&["leukocyte", "leucocyte", "white blood cell"], "The number of white blood cells, which are part of the defence. They also rise for a day after hard training."),
    (&["lymphocyte", "neutrophil", "monocyte", "eosinophil", "basophil"], "One kind of the white blood cells. The kinds are read together."),
    (&["platelet", "thrombocyte"], "The number of blood platelets, which help to close a wound."),
    (&["tsh", "thyrotropin", "thyroid stimulating"], "The signal from the brain that drives the thyroid. It usually moves against the hormones of the thyroid."),
    (&["thyroxine", "free t4", "ft4", "triiodothyronine", "free t3", "ft3"], "A hormone of the thyroid. It is read together with TSH."),
    (&["egfr", "glomerular"], "An estimate of how much blood the kidneys clean in a minute, worked out from creatinine, age and sex."),
    (&["creatinine", "kreatinin"], "A waste product of the muscles that the kidneys remove. More muscle and hard training raise it."),
    (&["cystatin"], "A protein that the kidneys remove. It depends less on muscle than creatinine."),
    (&[" urea "], "A waste product of protein that the kidneys remove."),
    (&["uric acid", "urate"], "A waste product that comes from certain foods and from the body's own cells."),
    (&["c-reactive", "crp"], "A protein that rises within hours when something in the body is inflamed. It does not say where."),
    (&["alanine amino", "alanine trans", " alt ", " alat ", " gpt "], "An enzyme that is found mostly in the liver."),
    (&["aspartate amino", "aspartate trans", " ast ", " asat ", " got "], "An enzyme of the liver and of the muscles. It can rise for days after hard training."),
    (&["gamma-glut", "gamma glut", "gamma-gt", " ggt "], "An enzyme of the liver and the bile ducts. Alcohol and some medicines raise it."),
    (&["alkaline phosphatase"], "An enzyme of the bile ducts and the bones."),
    (&["bilirubin"], "The yellow pigment that is left when old red blood cells are taken apart."),
    (&["creatine kinase", " ck "], "An enzyme of the muscles. It can be many times higher for days after hard training."),
    (&["vitamin d", "25-hydroxy", "calcidiol"], "The stored form of vitamin D. It is lower at the end of the winter."),
    (&["b12", "cobalamin", "folate", "folic"], "A vitamin that is needed for new blood cells and for the nerves."),
    (&["potassium", "sodium", "calcium", "magnesium", "chloride", "phosphate"], "A mineral that nerves, muscles and the balance of water depend on."),
    (&["prothrombin", " inr "], "How long the blood needs to clot. With some blood thinners the doctor sets the wanted range."),
    (&["albumin", " protein"], "Protein in the blood or in the urine. The sheet says which of the two was measured."),
    (&["glucose"], "Blood sugar at that moment. It matters whether you had eaten before."),
];

/// Nothing for a value that is not known here.
pub fn about(name: &str) -> Option<&'static str> {
    let name: String =
        name.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' }).collect();
    // An antibody carries the name of what it is against.
    if name.contains("antibod") {
        return None;
    }
    let name = format!(" {name} ");
    ABOUT.iter().find(|(parts, _)| parts.iter().any(|p| name.contains(p))).map(|a| a.1)
}

/// The laboratory value that the words of a question name, if any.
pub fn named(words: &[String]) -> Option<&str> {
    // These are words of their own too.
    let short = ["got", "alt", "ast", "protein", "glucose"];
    words
        .iter()
        .filter(|w| !short.contains(&w.as_str()))
        .find(|w| {
            let w = format!(" {w} ");
            ABOUT.iter().any(|(parts, _)| parts.iter().any(|p| !p.trim().contains(' ') && w.contains(p)))
        })
        .map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_more_special_name_wins() {
        let has = |name: &str, word: &str| assert!(about(name).unwrap().contains(word), "{name}: {:?}", about(name));
        has("LDL cholesterol", "from the liver");
        has("Cholesterol in HDL", "back to the liver");
        has("Hemoglobin A1c", "three months");
        has("Haemoglobin", "oxygen");
        has("Total cholesterol", "sum");
        has("TSH", "thyroid");
        has("ALT", "liver");
        has("Creatinine", "kidneys");
        has("ALT [U/L]", "liver");
        for other in ["Something else", "Cobalt", "TSH receptor antibodies"] {
            assert_eq!(about(other), None);
        }
    }

    #[test]
    fn no_text_judges() {
        for (_, text) in ABOUT {
            let lower = text.to_lowercase();
            assert!(!["your value", "danger", "healthy", "normal"].iter().any(|w| lower.contains(w)), "{text}");
        }
    }
}
