use questcord_core::Json;
use crate::sunbird::plugin::{
   host::sleep,
   http::{
      self,
      FetchError,
      Method as HttpMethod,
      Request as HttpRequest,
   },
};

const POLL_MS: u32 = 3_000;
const POLLS: u32 = 40;
const NONECAP_WAIT: &str = "30";
const NONECAP_POLLS: u32 = 4;
const TARGET_URL: &str = "https://discord.com";
const YESCAPTCHA_API: &str = "https://api.yescaptcha.com";
const NOCAPTCHAAI_API: &str = "https://api.nocaptchaai.com";
const NOPTCHA_API: &str = "https://api.noptcha.com";
const CAPSOLVER_API: &str = "https://api.capsolver.com";
const NONECAP_API: &str = "https://api.nonecap.com";
const NOPECHA_API: &str = "https://api.nopecha.com/v1/token/hcaptcha";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Provider {
   YesCaptcha,
   NoCaptchaAi,
   NopeCha,
   Noptcha,
   NoneCap,
   CapSolver,
}

impl Provider {
   pub(crate) fn parse(value: &str) -> Self {
      let key: String = value
         .trim()
         .chars()
         .filter(|ch| ch.is_ascii_alphanumeric())
         .map(|ch| ch.to_ascii_lowercase())
         .collect();
      match key.as_str() {
         "nocaptchaai" | "nocaptcha" => Self::NoCaptchaAi,
         "nopecha" => Self::NopeCha,
         "noptcha" => Self::Noptcha,
         "nonecap" => Self::NoneCap,
         "capsolver" => Self::CapSolver,
         _ => Self::YesCaptcha,
      }
   }

   pub(crate) const fn label(self) -> &'static str {
      match self {
         Self::YesCaptcha => "YesCaptcha",
         Self::NoCaptchaAi => "NoCaptchaAI",
         Self::NopeCha => "NopeCHA",
         Self::Noptcha => "NoptCHA",
         Self::NoneCap => "NoneCap",
         Self::CapSolver => "CapSolver",
      }
   }
}

#[derive(Clone, Debug)]
pub(crate) struct CaptchaChallenge {
   sitekey:    String,
   service:    String,
   session_id: Option<String>,
   rqdata:     Option<String>,
   rqtoken:    Option<String>,
}

impl CaptchaChallenge {
   pub(crate) fn from_body(body: &str) -> Option<Self> {
      let json = Json::parse(body)?;
      json.get("captcha_key")?;
      let sitekey = json
         .get("captcha_sitekey")
         .and_then(Json::as_str)?
         .to_owned();
      let service = json
         .get("captcha_service")
         .and_then(Json::as_str)
         .unwrap_or("hcaptcha")
         .to_owned();
      let text = |key: &str| {
         json.get(key)
            .and_then(Json::as_str)
            .map(str::to_owned)
      };
      Some(Self {
         sitekey,
         service,
         session_id: text("captcha_session_id"),
         rqdata: text("captcha_rqdata"),
         rqtoken: text("captcha_rqtoken"),
      })
   }

   pub(crate) fn retry_headers(&self, solved: &SolvedCaptcha) -> Vec<(String, String)> {
      let mut headers = vec![("X-Captcha-Key".to_owned(), solved.token.clone())];
      if let Some(rqtoken) = &self.rqtoken {
         headers.push(("X-Captcha-Rqtoken".to_owned(), rqtoken.clone()));
      }
      if let Some(session_id) = &self.session_id {
         headers.push(("X-Captcha-Session-Id".to_owned(), session_id.clone()));
      }
      if let Some(rqdata) = &self.rqdata {
         headers.push(("X-Captcha-Rqdata".to_owned(), rqdata.clone()));
      }
      if let Some(user_agent) = &solved.user_agent {
         headers.push(("User-Agent".to_owned(), user_agent.clone()));
      }
      headers
   }
}

#[derive(Debug)]
pub(crate) struct SolvedCaptcha {
   token: String,
   user_agent: Option<String>,
}

#[derive(Clone, Copy)]
struct TaskApi {
   base:               &'static str,
   task_type:          &'static str,
   fetch_user_agent:   bool,
   enterprise_payload: bool,
}

fn json_quote(text: &str) -> String {
   let mut out = String::with_capacity(text.len() + 2);
   out.push('"');
   for ch in text.chars() {
      match ch {
         '"' => out.push_str("\\\""),
         '\\' => out.push_str("\\\\"),
         '\n' => out.push_str("\\n"),
         '\r' => out.push_str("\\r"),
         '\t' => out.push_str("\\t"),
         c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
         c => out.push(c),
      }
   }
   out.push('"');
   out
}

fn encode_segment(text: &str) -> String {
   let mut out = String::with_capacity(text.len());
   for byte in text.bytes() {
      if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
         out.push(char::from(byte));
      } else {
         out.push_str(&format!("%{byte:02X}"));
      }
   }
   out
}

fn string_field(json: &Json, keys: &[&str]) -> Option<String> {
   keys.iter()
      .find_map(|key| json.get(key).and_then(Json::as_str))
      .map(str::trim)
      .filter(|text| !text.is_empty())
      .map(str::to_owned)
}

fn task_id_json(json: &Json) -> Option<String> {
   let value = json.get("taskId").or_else(|| json.get("task_id"))?;
   match value {
      Json::Str(text) if !text.trim().is_empty() => Some(json_quote(text.trim())),
      Json::Num(number) if number.is_finite() && *number >= 0.0 => Some(format!("{number:.0}")),
      _ => None,
   }
}

fn fetch_error_text(err: FetchError) -> String {
   format!("{err:?}")
}

fn json_headers() -> Vec<(String, String)> {
   vec![("Content-Type".to_owned(), "application/json".to_owned())]
}

async fn request(
   method: HttpMethod,
   url: String,
   headers: Vec<(String, String)>,
   body: Option<String>,
) -> Result<(u16, String), String> {
   let response = http::fetch(HttpRequest {
      method,
      url,
      headers,
      body: body.map(String::into_bytes),
   })
   .await
   .map_err(fetch_error_text)?;
   let text = String::from_utf8(response.body).map_err(|err| err.to_string())?;
   Ok((response.status, text))
}

fn response_error(status: u16, text: &str) -> String {
   let detail = Json::parse(text)
      .and_then(|json| {
         let nested = json.get("error");
         let code = string_field(&json, &["errorCode", "error_code", "code"])
            .or_else(|| nested.and_then(|error| string_field(error, &["code"])));
         let message = string_field(
            &json,
            &["errorDescription", "error_description", "message", "detail"],
         )
         .or_else(|| nested.and_then(|error| string_field(error, &["message", "description"])));
         match (code, message) {
            (Some(code), Some(message)) => Some(format!("{code}: {message}")),
            (None, Some(message)) => Some(message),
            (Some(code), None) => Some(code),
            (None, None) => None,
         }
      })
      .unwrap_or_else(|| text.chars().take(200).collect());
   format!("HTTP {status}: {detail}")
}

fn task_api_error(json: &Json) -> Option<String> {
   let failed = json
      .get("errorId")
      .and_then(Json::as_f64)
      .is_some_and(|id| id != 0.0)
      || json.get("success").and_then(Json::as_bool) == Some(false);
   if !failed {
      return None;
   }
   let code =
      string_field(json, &["errorCode", "error_code", "code"]).unwrap_or_else(|| "error".to_owned());
   let description = string_field(json, &["errorDescription", "error_description", "message"])
      .unwrap_or_else(|| "unknown".to_owned());
   Some(format!("{code}: {description}"))
}

fn solution_from(json: &Json) -> Result<SolvedCaptcha, String> {
   let solution = json
      .get("solution")
      .ok_or_else(|| "captcha result missing solution".to_owned())?;
   let token = string_field(solution, &["gRecaptchaResponse", "token", "data"])
      .ok_or_else(|| "captcha result missing token".to_owned())?;
   let user_agent = string_field(solution, &["userAgent", "user_agent"]);
   Ok(SolvedCaptcha { token, user_agent })
}

async fn solve_task_api(
   api: TaskApi,
   api_key: &str,
   challenge: &CaptchaChallenge,
) -> Result<SolvedCaptcha, String> {
   let agent = if api.fetch_user_agent {
      let (status, text) = request(
         HttpMethod::Get,
         format!("{}/useragent", api.base),
         Vec::new(),
         None,
      )
      .await?;
      if status != 200 {
         return Err(format!("useragent HTTP {status}"));
      }
      text.trim().to_owned()
   } else {
      String::new()
   };

   let mut task = format!(
      "{{\"type\":{},\"websiteURL\":{},\"websiteKey\":{},\"isInvisible\":false",
      json_quote(api.task_type),
      json_quote(TARGET_URL),
      json_quote(&challenge.sitekey),
   );
   if !agent.is_empty() {
      task.push_str(&format!(",\"userAgent\":{}", json_quote(&agent)));
   }
   if let Some(rqdata) = &challenge.rqdata {
      if api.enterprise_payload {
         task.push_str(&format!(
            ",\"enterprisePayload\":{{\"rqdata\":{}}}",
            json_quote(rqdata)
         ));
      } else {
         task.push_str(&format!(",\"rqdata\":{}", json_quote(rqdata)));
      }
   }
   task.push('}');
   let create = format!(
      "{{\"clientKey\":{},\"task\":{task}}}",
      json_quote(api_key)
   );

   let (status, text) = request(
      HttpMethod::Post,
      format!("{}/createTask", api.base),
      json_headers(),
      Some(create),
   )
   .await?;
   if status != 200 {
      return Err(response_error(status, &text));
   }
   let created =
      Json::parse(&text).ok_or_else(|| "createTask returned invalid JSON".to_owned())?;
   if let Some(error) = task_api_error(&created) {
      return Err(error);
   }
   if created.get("status").and_then(Json::as_str) == Some("ready") {
      return solution_from(&created);
   }
   let task_id = task_id_json(&created)
      .ok_or_else(|| "createTask returned no taskId".to_owned())?;
   let poll_body = format!(
      "{{\"clientKey\":{},\"taskId\":{task_id}}}",
      json_quote(api_key)
   );

   for _ in 0..POLLS {
      sleep(POLL_MS).await;
      let (status, text) = request(
         HttpMethod::Post,
         format!("{}/getTaskResult", api.base),
         json_headers(),
         Some(poll_body.clone()),
      )
      .await?;
      if status != 200 {
         return Err(response_error(status, &text));
      }
      let checked =
         Json::parse(&text).ok_or_else(|| "getTaskResult returned invalid JSON".to_owned())?;
      if let Some(error) = task_api_error(&checked) {
         return Err(error);
      }
      if checked.get("status").and_then(Json::as_str) != Some("ready") {
         continue;
      }
      return solution_from(&checked);
   }
   Err("captcha solve timed out".to_owned())
}

async fn solve_nopecha(api_key: &str, challenge: &CaptchaChallenge) -> Result<SolvedCaptcha, String> {
   let mut body = format!(
      "{{\"sitekey\":{},\"url\":{}",
      json_quote(&challenge.sitekey),
      json_quote(TARGET_URL),
   );
   if let Some(rqdata) = &challenge.rqdata {
      body.push_str(&format!(",\"rqdata\":{}", json_quote(rqdata)));
   }
   body.push('}');
   let mut headers = json_headers();
   headers.push(("Authorization".to_owned(), format!("Bearer {api_key}")));

   let (status, text) = request(
      HttpMethod::Post,
      NOPECHA_API.to_owned(),
      headers.clone(),
      Some(body),
   )
   .await?;
   if status != 200 {
      return Err(response_error(status, &text));
   }
   let created =
      Json::parse(&text).ok_or_else(|| "NopeCHA submit returned invalid JSON".to_owned())?;
   if let Some(message) = string_field(&created, &["message", "error"]) {
      return Err(message);
   }
   let job = string_field(&created, &["data"])
      .ok_or_else(|| "NopeCHA submit returned no job id".to_owned())?;
   let url = format!("{NOPECHA_API}?id={}", encode_segment(&job));

   for _ in 0..POLLS {
      sleep(POLL_MS).await;
      let (status, text) = request(
         HttpMethod::Get,
         url.clone(),
         headers.clone(),
         None,
      )
      .await?;
      if status == 409 {
         continue;
      }
      if status != 200 {
         return Err(response_error(status, &text));
      }
      let checked =
         Json::parse(&text).ok_or_else(|| "NopeCHA result returned invalid JSON".to_owned())?;
      if let Some(token) = string_field(&checked, &["data"]) {
         return Ok(SolvedCaptcha { token, user_agent: None });
      }
      if let Some(message) = string_field(&checked, &["message", "error"]) {
         return Err(message);
      }
   }
   Err("captcha solve timed out".to_owned())
}

fn nonecap_result(json: &Json) -> Result<Option<SolvedCaptcha>, String> {
   let raw = json.get("status").and_then(Json::as_str).unwrap_or("");
   let status: String = raw
      .trim()
      .chars()
      .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
      .map(|ch| ch.to_ascii_lowercase())
      .collect();
   match status.as_str() {
      "solved" => {
         let token = string_field(json, &["token"])
            .ok_or_else(|| "NoneCap result missing token".to_owned())?;
         let user_agent = string_field(json, &["user_agent"]);
         Ok(Some(SolvedCaptcha { token, user_agent }))
      },
      "pending" | "solving" | "processing" | "queued" => Ok(None),
      "failed" | "expired" | "cancelled" => {
         let detail = json
            .get("error")
            .and_then(|error| string_field(error, &["message", "code"]))
            .or_else(|| string_field(json, &["message"]))
            .unwrap_or_else(|| format!("NoneCap solve {raw}"));
         Err(detail)
      },
      _ => Err(format!("NoneCap solve ended with status {raw}")),
   }
}

async fn solve_nonecap(api_key: &str, challenge: &CaptchaChallenge) -> Result<SolvedCaptcha, String> {
   let kind = if challenge.rqdata.is_some() {
      "hcaptcha_enterprise"
   } else {
      "hcaptcha"
   };
   let mut body = format!(
      "{{\"type\":\"{kind}\",\"sitekey\":{},\"url\":{}",
      json_quote(&challenge.sitekey),
      json_quote(TARGET_URL),
   );
   if let Some(rqdata) = &challenge.rqdata {
      body.push_str(&format!(",\"rqdata\":{}", json_quote(rqdata)));
   }
   body.push('}');
   let mut headers = json_headers();
   headers.push(("Authorization".to_owned(), format!("Bearer {api_key}")));

   let (status, text) = request(
      HttpMethod::Post,
      format!("{NONECAP_API}/v1/solves?wait={NONECAP_WAIT}"),
      headers.clone(),
      Some(body),
   )
   .await?;
   if status != 200 && status != 202 {
      return Err(response_error(status, &text));
   }
   let mut json =
      Json::parse(&text).ok_or_else(|| "NoneCap returned invalid JSON".to_owned())?;
   let mut polls = 0;

   loop {
      if let Some(solved) = nonecap_result(&json)? {
         return Ok(solved);
      }
      if polls >= NONECAP_POLLS {
         break;
      }
      polls += 1;
      let id = string_field(&json, &["id"])
         .ok_or_else(|| "NoneCap returned no solve id".to_owned())?;
      let (next_status, next_text) = request(
         HttpMethod::Get,
         format!(
            "{NONECAP_API}/v1/solves/{}?wait={NONECAP_WAIT}",
            encode_segment(&id)
         ),
         headers.clone(),
         None,
      )
      .await?;
      if next_status != 200 && next_status != 202 {
         return Err(response_error(next_status, &next_text));
      }
      json = Json::parse(&next_text)
         .ok_or_else(|| "NoneCap returned invalid JSON".to_owned())?;
   }
   Err("captcha solve timed out".to_owned())
}

pub(crate) async fn solve_captcha(
   provider: Provider,
   api_key: &str,
   challenge: &CaptchaChallenge,
) -> Result<SolvedCaptcha, String> {
   if !challenge.service.eq_ignore_ascii_case("hcaptcha") {
      return Err(format!("unsupported captcha service {}", challenge.service));
   }
   let api = match provider {
      Provider::YesCaptcha => TaskApi {
         base:               YESCAPTCHA_API,
         task_type:          "HCaptchaTaskProxyless",
         fetch_user_agent:   true,
         enterprise_payload: false,
      },
      Provider::NoCaptchaAi => TaskApi {
         base:               NOCAPTCHAAI_API,
         task_type:          "HCaptchaTaskProxyLess",
         fetch_user_agent:   false,
         enterprise_payload: false,
      },
      Provider::Noptcha => TaskApi {
         base:               NOPTCHA_API,
         task_type:          "HCaptchaTaskProxyless",
         fetch_user_agent:   false,
         enterprise_payload: false,
      },
      Provider::CapSolver => TaskApi {
         base:               CAPSOLVER_API,
         task_type:          "HCaptchaTaskProxyLess",
         fetch_user_agent:   false,
         enterprise_payload: true,
      },
      Provider::NopeCha => return solve_nopecha(api_key, challenge).await,
      Provider::NoneCap => return solve_nonecap(api_key, challenge).await,
   };
   solve_task_api(api, api_key, challenge).await
}
