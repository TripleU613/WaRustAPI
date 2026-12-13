//! Offline status ranking inputs.
use std::io::Read;
use whatsapp_api::{
    Error,
    model::status_ranking::{DailyRow, RefreshInput, engagement},
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    day: i64,
    week: i64,
    thirty_days: i64,
    users: Vec<i64>,
    rows: Vec<DailyRow>,
}

fn read<T: serde::de::DeserializeOwned>() -> Result<T, Error> {
    const MAX: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(Error::invalid("status_engagement", "input exceeds 8 MiB"));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| Error::invalid("status_engagement", "expected status ranking JSON on stdin"))
}

pub fn refresh(json: bool) -> Result<(), Error> {
    let results = read::<RefreshInput>()?.preview()?;
    if json {
        serde_json::to_writer(std::io::stdout().lock(), &results).map_err(std::io::Error::other)?;
        println!();
    } else {
        println!(
            "{} of {} requested positions need refresh",
            results.iter().filter(|r| r.refresh).count(),
            results.len()
        );
    }
    Ok(())
}

pub fn run(json: bool) -> Result<(), Error> {
    let input: Input = read()?;
    let groups = engagement(&input.rows, input.day, input.week, input.thirty_days)?;
    let users: Vec<_> = input.users.iter().map(|id| groups.get(id)).collect();
    if json {
        serde_json::to_writer(std::io::stdout().lock(), &users).map_err(std::io::Error::other)?;
        println!();
    } else {
        println!(
            "{} of {} requested positions have engagement rows",
            users.iter().flatten().count(),
            users.len()
        );
    }
    Ok(())
}

pub fn cache(json: bool) -> Result<(), Error> {
    use whatsapp_api::model::status_ranking::cache::CacheInput;
    let writes = read::<CacheInput>()?.writes()?;
    if json {
        let hex: Vec<_> = writes.into_iter().map(|v| v.map(hex::encode)).collect();
        serde_json::to_writer(std::io::stdout().lock(), &hex).map_err(std::io::Error::other)?;
        println!();
    } else {
        println!(
            "{} of {} requested positions have cache writes",
            writes.iter().flatten().count(),
            writes.len()
        );
    }
    Ok(())
}

pub fn cache_read(json: bool) -> Result<(), Error> {
    use whatsapp_api::model::status_ranking::{
        PostCache, PostRow,
        features::{Activity, FeatureSelection, Viewer},
        forest::{Forest, Prediction, logistic::Logistic},
        order::{OrderKey, presentation_order},
        score_cache::ScoreCache,
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PostHistory {
        rows: Vec<PostRow>,
        #[serde(default)]
        cache: PostCache,
    }
    use whatsapp_api::model::status_ranking::cache::{
        CacheInput, ChatContext, Lookup, StoredParticipants,
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        source: CacheInput,
        blobs: Vec<(i64, String)>,
        stored_participants: Option<StoredParticipants>,
        chat_context: Option<ChatContext>,
        post_history: Option<PostHistory>,
        #[serde(default)]
        include_rates: bool,
        feature_selection: Option<FeatureSelection>,
        activity: Option<Activity>,
        viewer: Option<Viewer>,
        forest: Option<Forest>,
        logistic: Option<Logistic>,
        order_keys: Option<Vec<OrderKey>>,
        score_cache: Option<ScoreCache>,
    }
    let Request {
        source,
        blobs,
        stored_participants,
        chat_context,
        post_history,
        include_rates,
        feature_selection,
        activity,
        viewer,
        forest,
        logistic,
        order_keys,
        mut score_cache,
    } = read()?;
    let bytes = blobs
        .into_iter()
        .map(|(id, value)| hex::decode(value).map(|v| (id, v)))
        .collect::<Result<_, _>>()
        .map_err(|_| Error::invalid("status_cache_read", "expected hexadecimal cache values"))?;
    let posts = post_history
        .map(|mut history| {
            let input = &source.input;
            history
                .cache
                .counts(&history.rows, input.day, input.week, input.thirty_days)
        })
        .transpose()?;
    if activity.is_some() && feature_selection.is_none() {
        return Err(Error::invalid(
            "status_cache_read",
            "activity requires feature_selection",
        ));
    }
    if let Some(keys) = &order_keys {
        if keys.len() != source.input.users.len() {
            return Err(Error::invalid(
                "status_cache_read",
                "order_keys requires one entry per input position",
            ));
        }
        if !json {
            return Err(Error::invalid(
                "status_cache_read",
                "order_keys requires JSON output",
            ));
        }
    }
    if logistic.is_some() && (forest.is_some() || feature_selection.is_none()) {
        return Err(Error::invalid(
            "status_cache_read",
            "logistic requires feature_selection and excludes forest",
        ));
    }
    if forest.is_some() && viewer.is_none() {
        return Err(Error::invalid(
            "status_cache_read",
            "forest requires viewer and feature_selection",
        ));
    }
    let categories = match (viewer, feature_selection.as_ref()) {
        (Some(viewer), Some(selection)) => Some(viewer.categories(selection)),
        (Some(_), None) => {
            return Err(Error::invalid(
                "status_cache_read",
                "viewer requires feature_selection",
            ));
        }
        (None, _) => None,
    };
    let users = source.input.users.clone();
    if score_cache.is_some() && !json {
        return Err(Error::invalid(
            "status_cache_read",
            "score_cache requires JSON output",
        ));
    }
    let mut results = match chat_context {
        Some(context) => source.read_with_context(bytes, stored_participants, context)?,
        None => source.read_with_participants(bytes, stored_participants)?,
    };
    for row in &mut results {
        row.my_posts = posts;
    }
    if json {
        use serde::Serializer;
        #[derive(serde::Serialize)]
        struct Preview<'a> {
            #[serde(flatten)]
            input: &'a whatsapp_api::model::status_ranking::cache::RankingInputs,
            #[serde(skip_serializing_if = "Option::is_none")]
            prediction: Option<Prediction>,
            #[serde(skip_serializing_if = "Option::is_none")]
            score_source: Option<&'static str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            presentation_position: Option<usize>,
            #[serde(skip_serializing_if = "Option::is_none")]
            rates: Option<std::collections::BTreeMap<String, f64>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            categorical_features: Option<std::collections::BTreeMap<String, String>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            numeric_features: Option<std::collections::BTreeMap<String, serde_json::Number>>,
        }
        let project = |index: usize| {
            let input = &results[index];
            let categorical_features = categories.as_ref().map(|categories| {
                let story = activity
                    .as_ref()
                    .and_then(|snapshot| snapshot.stories.as_ref()?.rows.get(&users[index]));
                categories.for_row(story, input)
            });
            let numeric_features = feature_selection.as_ref().map(|selection| match &activity {
                Some(snapshot) => snapshot.numeric_for(selection, users[index], input),
                None => selection.numeric(input),
            });
            (numeric_features, categorical_features)
        };
        let hits = score_cache.as_ref().map(|cache| {
            users
                .iter()
                .map(|user| cache.get(*user).is_some())
                .collect::<Vec<_>>()
        });
        let predict =
            |index: usize,
             numeric: &std::collections::BTreeMap<String, serde_json::Number>,
             strings: Option<&std::collections::BTreeMap<String, String>>| {
                if let Some(model) = &logistic {
                    Some(model.predict(numeric, results[index].windows.thirty_days))
                } else {
                    Some(forest.as_ref()?.predict(numeric, strings?))
                }
            };
        let scoring = forest.is_some() || logistic.is_some();
        if let Some(cache) = &mut score_cache
            && scoring
        {
            cache.refresh(&users, |i| {
                let (numeric, strings) = project(i);
                predict(i, &numeric?, strings.as_ref())
            });
        }
        let preview = |(index, input)| {
            let (numeric_features, categorical_features) = project(index);
            let prediction = match &score_cache {
                Some(cache) => cache.get(users[index]).cloned(),
                None => numeric_features
                    .as_ref()
                    .and_then(|numeric| predict(index, numeric, categorical_features.as_ref())),
            };
            let score_source = hits.as_ref().map(|found| {
                if found[index] {
                    "cached"
                } else if prediction.is_some() {
                    "computed"
                } else {
                    "missing"
                }
            });
            Preview {
                input,
                categorical_features,
                numeric_features,
                prediction,
                score_source,
                presentation_position: None,
                rates: include_rates.then(|| input.windows.ranking_rates(posts)),
            }
        };
        let mut serializer = serde_json::Serializer::new(std::io::stdout().lock());
        let previews = results.iter().enumerate().map(preview);
        if let Some(keys) = order_keys {
            // Retain only sort keys during the first pass. Numeric and category
            // maps can be large and are needed for only one row at a time.
            let rows: Vec<_> = if let Some(cache) = &score_cache {
                keys.into_iter()
                    .zip(users.iter().map(|id| cache.get(*id).map(|p| p.score)))
                    .collect()
            } else if !scoring {
                keys.into_iter().map(|k| (k, None)).collect()
            } else {
                keys.into_iter()
                    .zip(previews.clone().map(|row| row.prediction.map(|p| p.score)))
                    .collect()
            };
            let mut positions = vec![0; rows.len()];
            for (rank, index) in presentation_order(&rows).into_iter().enumerate() {
                positions[index] = rank + 1;
            }
            serializer.collect_seq(previews.zip(positions).map(|(mut row, pos)| {
                row.presentation_position = Some(pos);
                row
            }))
        } else {
            serializer.collect_seq(previews)
        }
        .map_err(std::io::Error::other)?;
        println!();
    } else {
        println!(
            "{} of {} requested positions used cached engagement",
            results.iter().filter(|r| r.lookup == Lookup::Hit).count(),
            results.len()
        );
    }
    Ok(())
}
