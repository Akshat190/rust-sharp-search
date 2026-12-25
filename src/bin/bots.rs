//! Live benchmark: fetches pages behind bot detection and prints a score (port of tests/bots.py).
//!
//! Usage: bots [--system NAME]
//! Sites also judge the IP address, so the score differs between networks and runs.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::stream::{self, StreamExt};
use sharp_search::fetch::{FetchConfig, fetch};

const WORKERS: usize = 5;
const MAX_REASON: usize = 76;

/// (bot-detection system, URL, phrase from the page's own content).
const SITES: &[(&str, &str, &str)] = &[
    (
        "Cloudflare",
        "https://stackoverflow.com/questions/11227809/why-is-processing-a-sorted-array-faster-than-processing-an-unsorted-array",
        "branch prediction",
    ),
    (
        "Cloudflare",
        "https://www.npmjs.com/package/react",
        "JavaScript library",
    ),
    (
        "Cloudflare",
        "https://www.glassdoor.com/Overview/Working-at-Google-EI_IE9079.11,17.htm",
        "Google",
    ),
    (
        "Cloudflare",
        "https://www.crunchbase.com/organization/anthropic",
        "Anthropic",
    ),
    (
        "Cloudflare",
        "https://www.economist.com/the-world-in-brief",
        "world in brief",
    ),
    (
        "Cloudflare",
        "https://www.scrapingcourse.com/cloudflare-challenge",
        "You bypassed the Cloudflare challenge",
    ),
    (
        "Cloudflare",
        "https://www.indeed.com/jobs?q=python+developer",
        "Python Developer",
    ),
    (
        "Cloudflare",
        "https://medium.com/tag/programming",
        "Programming",
    ),
    (
        "Cloudflare",
        "https://genius.com/Queen-bohemian-rhapsody-lyrics",
        "Galileo",
    ),
    (
        "Cloudflare",
        "https://www.coinbase.com/price/bitcoin",
        "About Bitcoin",
    ),
    (
        "Cloudflare",
        "https://www.trovaprezzi.it/prezzo_ferramenta_scheda_caldaia_baxi.aspx",
        "Baxi",
    ),
    ("Cloudflare", "https://www.idealista.it/", "appartamenti"),
    (
        "Cloudflare",
        "https://www.researchgate.net/topic/Machine-Learning",
        "Machine Learning",
    ),
    (
        "Cloudflare",
        "https://www.quora.com/What-is-Python",
        "programming language",
    ),
    (
        "Cloudflare",
        "https://www.mediaworld.it/",
        "Elettrodomestici",
    ),
    ("Cloudflare", "https://www.manomano.it/", "fai da te"),
    (
        "Akamai",
        "https://www.nike.com/w/mens-shoes-nik1zy7ok",
        "Sneakers",
    ),
    ("Akamai", "https://www.adidas.com/us/men-shoes", "Shoes"),
    (
        "Akamai",
        "https://www.homedepot.com/b/Tools-Power-Tools/N-5yc1vZc298",
        "Power Tools",
    ),
    (
        "Akamai",
        "https://www.ebay.com/sch/i.html?_nkw=lego",
        "LEGO",
    ),
    (
        "Akamai",
        "https://www.delta.com/us/en/flight-deals/overview",
        "Flight Deals",
    ),
    (
        "Akamai",
        "https://www.washingtonpost.com/technology/",
        "Technology",
    ),
    (
        "Akamai",
        "https://www.sec.gov/cgi-bin/browse-edgar?action=getcompany&CIK=0000320193&type=10-K",
        "Apple Inc",
    ),
    ("Akamai", "https://www.idealo.it/", "Confronta"),
    (
        "DataDome",
        "https://www.leboncoin.fr/recherche?text=velo",
        "Annonces",
    ),
    (
        "DataDome",
        "https://www.nytimes.com/section/technology",
        "Technology",
    ),
    (
        "DataDome",
        "https://www.thefork.com/restaurants/paris-c415144",
        "restaurant",
    ),
    (
        "DataDome",
        "https://www.etsy.com/search?q=ceramic+mug",
        "mug",
    ),
    (
        "DataDome",
        "https://www.tripadvisor.com/Tourism-g187791-Rome_Lazio-Vacations.html",
        "Rome",
    ),
    (
        "DataDome",
        "https://www.yelp.com/search?find_desc=pizza&find_loc=New+York%2C+NY",
        "Pizza",
    ),
    (
        "DataDome",
        "https://www.reuters.com/technology/",
        "Technology",
    ),
    (
        "DataDome",
        "https://www.g2.com/products/slack/reviews",
        "Slack",
    ),
    (
        "DataDome",
        "https://www.subito.it/annunci-italia/vendita/usato/?q=caldaia",
        "annunci",
    ),
    ("DataDome", "https://www.leroymerlin.it/", "Giardino"),
    (
        "DataDome",
        "https://www.immobiliare.it/vendita-case/roma/",
        "Roma",
    ),
    (
        "PerimeterX",
        "https://www.zillow.com/seattle-wa/",
        "Homes For Sale",
    ),
    (
        "PerimeterX",
        "https://www.walmart.com/search?q=lego",
        "LEGO",
    ),
    (
        "PerimeterX",
        "https://www.fiverr.com/search/gigs?query=logo+design",
        "logo design",
    ),
    (
        "PerimeterX",
        "https://www.bloomberg.com/quote/AAPL:US",
        "Apple",
    ),
    (
        "PerimeterX",
        "https://seekingalpha.com/symbol/AAPL",
        "Apple",
    ),
    (
        "PerimeterX",
        "https://www.skyscanner.net/flights-to/rome/cheap-flights-to-rome.html",
        "Flights to Rome",
    ),
    (
        "Kasada",
        "https://arcteryx.com/us/en/c/mens/shell-jackets",
        "Jacket",
    ),
    (
        "Kasada",
        "https://www.realestate.com.au/buy/in-sydney,+nsw+2000/list-1",
        "Sydney",
    ),
    ("Kasada", "https://www.chewy.com/b/dog-food-332", "Dog Food"),
    (
        "AWS WAF",
        "https://www.imdb.com/title/tt0111161/",
        "Shawshank",
    ),
    (
        "AWS WAF",
        "https://www.trustpilot.com/review/www.amazon.com",
        "TrustScore",
    ),
    (
        "AWS WAF",
        "https://www.redfin.com/city/16163/WA/Seattle",
        "Seattle",
    ),
    (
        "Imperva",
        "https://www.pokemoncenter.com/category/plush",
        "Plush",
    ),
    (
        "Imperva",
        "https://www.coles.com.au/browse/fruit-vegetables",
        "Fruit",
    ),
    ("Anubis", "https://lore.kernel.org/lkml/", "PATCH"),
    (
        "Anubis",
        "https://sourceware.org/bugzilla/describecomponents.cgi?product=glibc",
        "libc",
    ),
    (
        "Anubis",
        "https://trac.ffmpeg.org/wiki/Encode/H.264",
        "libx264",
    ),
    (
        "Fastly",
        "https://www.jstor.org/subject/computerscience",
        "Computer Science",
    ),
    (
        "In-house",
        "https://www.reddit.com/r/programming/",
        "/r/programming/comments/",
    ),
    (
        "In-house",
        "https://www.linkedin.com/company/microsoft",
        "followers",
    ),
    (
        "In-house",
        "https://www.amazon.com/s?k=mechanical+keyboard",
        "results for",
    ),
    (
        "In-house",
        "https://www.amazon.it/s?k=scheda+caldaia+baxi",
        "Baxi",
    ),
    (
        "In-house",
        "https://www.google.com/search?q=wikipedia",
        "wikipedia.org",
    ),
    (
        "In-house",
        "https://www.bing.com/search?q=wikipedia",
        "wikipedia.org",
    ),
    (
        "In-house",
        "https://duckduckgo.com/html/?q=wikipedia",
        "wikipedia.org",
    ),
    (
        "In-house",
        "https://www.expedia.com/Rome-Hotels.d179899.Travel-Guide-Hotels",
        "Rome",
    ),
];

async fn failure(url: &str, phrase: &str, cfg: &FetchConfig) -> Option<String> {
    match fetch(url, cfg).await {
        Ok(page) => {
            if page.text.to_lowercase().contains(&phrase.to_lowercase()) {
                None
            } else {
                let collapsed = page.text.split_whitespace().collect::<Vec<_>>().join(" ");
                if collapsed.is_empty() {
                    Some("empty page".to_string())
                } else {
                    let short: String = collapsed.chars().take(80).collect();
                    Some(format!("got \"{short}\""))
                }
            }
        }
        Err(error) => {
            let text = error.to_string();
            Some(
                text.strip_prefix("could not load the page: ")
                    .unwrap_or(&text)
                    .to_string(),
            )
        }
    }
}

#[tokio::main]
async fn main() {
    let filter: Option<String> = {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match args.as_slice() {
            [] => None,
            [flag, name] if flag == "--system" => Some(name.clone()),
            _ => {
                eprintln!("Usage: bots [--system NAME]");
                std::process::exit(2);
            }
        }
    };
    let mut cfg = FetchConfig::default();
    cfg.timeout = Duration::from_secs(45);

    // Keep the original system order and group sites by system.
    let mut order: Vec<&str> = Vec::new();
    let mut grouped: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for (system, url, phrase) in SITES {
        if let Some(only) = &filter {
            if system != only {
                continue;
            }
        }
        if !grouped.contains_key(system) {
            order.push(system);
        }
        grouped.entry(system).or_default().push((url, phrase));
    }
    if order.is_empty() {
        eprintln!("No sites for that system.");
        std::process::exit(2);
    }
    let total: usize = grouped.values().map(Vec::len).sum();
    println!("Fetching {total} pages behind bot detection\n");

    let cfg = &cfg;
    let mut failed: Vec<(&str, String, String)> = Vec::new();
    let widest = grouped.values().map(Vec::len).max().unwrap_or(0);

    for system in &order {
        let sites = &grouped[system];
        let results: Vec<Option<String>> = stream::iter(
            sites
                .iter()
                .map(|(url, phrase)| async move { failure(url, phrase, cfg).await }),
        )
        .buffer_unordered(WORKERS)
        .collect()
        .await;
        let mut line = format!("  {system:<12}");
        let mut passed = 0usize;
        for ((url, _), reason) in sites.iter().zip(results) {
            match reason {
                None => {
                    passed += 1;
                    line.push('\u{2713}');
                }
                Some(reason) => {
                    line.push('\u{2717}');
                    let host = url::Url::parse(url)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_string))
                        .unwrap_or_default();
                    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
                    failed.push((system, host, reason));
                }
            }
        }
        let pad = widest.saturating_sub(sites.len());
        println!("{line}{}  {passed}/{}", " ".repeat(pad), sites.len());
    }
    if !failed.is_empty() {
        println!("\nFailed ({})\n", failed.len());
        for (system, site, reason) in &failed {
            let reason = if reason.chars().count() <= MAX_REASON {
                reason.clone()
            } else {
                let mut short: String = reason.chars().take(MAX_REASON - 2).collect();
                short.push_str("\u{2026}\"");
                short
            };
            println!("  {system:<12}{site:<20}{reason}");
        }
    }
    let passed = total - failed.len();
    println!("\nScore: {passed}/{total} ({}%)", passed * 100 / total);
}
