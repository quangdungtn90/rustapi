import { buildCurlCommand } from "@/composables/useCurlExport";
import type { AuthConfig, HttpRequestInput, KeyValueItem } from "@/types/http";

export type CodeLanguage =
  | "curl"
  | "js-fetch"
  | "ts-axios"
  | "python-requests"
  | "rust-reqwest"
  | "go-http"
  | "csharp-http";

export interface CodeLanguageOption {
  value: CodeLanguage;
  label: string;
}

export const CODE_LANGUAGE_OPTIONS: CodeLanguageOption[] = [
  { value: "curl", label: "cURL" },
  { value: "js-fetch", label: "JavaScript (fetch)" },
  { value: "ts-axios", label: "TypeScript (axios)" },
  { value: "python-requests", label: "Python (requests)" },
  { value: "rust-reqwest", label: "Rust (reqwest)" },
  { value: "go-http", label: "Go (net/http)" },
  { value: "csharp-http", label: "C# (HttpClient)" },
];

function buildFullUrl(req: HttpRequestInput): string {
  const base = req.url.trim() || "https://api.example.com";
  const params = req.queryParams.filter((p) => p.enabled && p.key.trim() !== "");
  const auth = req.auth ?? { type: "none" };
  if (auth.type === "apiKey" && auth.addTo === "query" && auth.key.trim()) {
    params.push({ key: auth.key.trim(), value: auth.value, enabled: true });
  }
  if (params.length === 0) return base;
  const qs = params.map((p) => `${p.key}=${p.value}`).join("&");
  return base.includes("?") ? `${base}&${qs}` : `${base}?${qs}`;
}

function buildEffectiveHeaders(req: HttpRequestInput): KeyValueItem[] {
  const headers: KeyValueItem[] = req.headers
    .filter((h) => h.enabled && h.key.trim() !== "")
    .map((h) => ({ ...h }));

  const hasHeader = (name: string) =>
    headers.some((h) => h.key.trim().toLowerCase() === name.toLowerCase());

  const auth: AuthConfig = req.auth ?? { type: "none" };
  if (auth.type === "bearer" && auth.token.trim() && !hasHeader("authorization")) {
    headers.push({ key: "Authorization", value: `Bearer ${auth.token}`, enabled: true });
  } else if (auth.type === "basic" && !hasHeader("authorization")) {
    headers.push({
      key: "Authorization",
      value: `Basic <base64(${auth.username}:${auth.password})>`,
      enabled: true,
    });
  } else if (auth.type === "apiKey" && auth.addTo === "header" && auth.key.trim()) {
    if (!hasHeader(auth.key)) {
      headers.push({ key: auth.key.trim(), value: auth.value, enabled: true });
    }
  } else if (auth.type === "customHeaders") {
    for (const h of auth.headers) {
      if (h.enabled && h.key.trim() && !hasHeader(h.key)) {
        headers.push({ ...h });
      }
    }
  }

  if ((req.body.type === "json" || req.body.type === "graphql") && !hasHeader("content-type")) {
    headers.push({ key: "Content-Type", value: "application/json", enabled: true });
  } else if (req.body.type === "text" && !hasHeader("content-type")) {
    headers.push({
      key: "Content-Type",
      value: req.body.contentType || "text/plain; charset=utf-8",
      enabled: true,
    });
  } else if (req.body.type === "urlEncoded" && !hasHeader("content-type")) {
    headers.push({
      key: "Content-Type",
      value: "application/x-www-form-urlencoded",
      enabled: true,
    });
  }

  return headers;
}

function getBodyString(req: HttpRequestInput): string | null {
  switch (req.body.type) {
    case "none":
      return null;
    case "json":
      return req.body.content;
    case "graphql": {
      let varsObj: unknown = undefined;
      if (req.body.variables.trim()) {
        try {
          varsObj = JSON.parse(req.body.variables);
        } catch {
          varsObj = req.body.variables;
        }
      }
      return JSON.stringify(
        varsObj !== undefined
          ? { query: req.body.query, variables: varsObj }
          : { query: req.body.query },
      );
    }
    case "text":
      return req.body.content;
    case "urlEncoded":
      return req.body.items
        .filter((i) => i.enabled && i.key.trim() !== "")
        .map((i) => `${encodeURIComponent(i.key)}=${encodeURIComponent(i.value)}`)
        .join("&");
    case "formData":
      return null;
    case "binary":
      return `<binary file: ${req.body.filePath || "file.bin"}>`;
  }
}

function escapeDouble(s: string): string {
  return s.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, "\\n").replace(/\r/g, "");
}

function generateJsFetch(req: HttpRequestInput): string {
  const url = buildFullUrl(req);
  const headers = buildEffectiveHeaders(req);
  const bodyStr = getBodyString(req);

  const lines: string[] = [];
  if (req.body.type === "formData") {
    lines.push("const formData = new FormData();");
    for (const item of req.body.items) {
      if (!item.enabled || !item.key.trim()) continue;
      if (item.kind === "file") {
        lines.push(`// formData.append("${escapeDouble(item.key)}", fileInput, "${escapeDouble(item.filePath)}");`);
      } else {
        lines.push(`formData.append("${escapeDouble(item.key)}", "${escapeDouble(item.value)}");`);
      }
    }
    lines.push("");
  }

  lines.push(`const response = await fetch("${escapeDouble(url)}", {`);
  lines.push(`  method: "${req.method}",`);
  if (headers.length > 0) {
    lines.push("  headers: {");
    for (const h of headers) {
      lines.push(`    "${escapeDouble(h.key)}": "${escapeDouble(h.value)}",`);
    }
    lines.push("  },");
  }
  if (req.body.type === "formData") {
    lines.push("  body: formData,");
  } else if (bodyStr !== null) {
    if (req.body.type === "json") {
      lines.push(`  body: JSON.stringify(${bodyStr.trim() || "{}"}),`);
    } else {
      lines.push(`  body: "${escapeDouble(bodyStr)}",`);
    }
  }
  lines.push("});");
  lines.push("");
  lines.push("const data = await response.text();");
  lines.push("console.log(response.status, data);");
  return lines.join("\n");
}

function generateTsAxios(req: HttpRequestInput): string {
  const url = buildFullUrl(req);
  const headers = buildEffectiveHeaders(req);
  const bodyStr = getBodyString(req);

  const lines: string[] = ['import axios from "axios";', ""];
  lines.push("const response = await axios.request({");
  lines.push(`  method: "${req.method}",`);
  lines.push(`  url: "${escapeDouble(url)}",`);
  if (headers.length > 0) {
    lines.push("  headers: {");
    for (const h of headers) {
      lines.push(`    "${escapeDouble(h.key)}": "${escapeDouble(h.value)}",`);
    }
    lines.push("  },");
  }
  if (bodyStr !== null) {
    if (req.body.type === "json") {
      lines.push(`  data: ${bodyStr.trim() || "{}"},`);
    } else {
      lines.push(`  data: "${escapeDouble(bodyStr)}",`);
    }
  }
  lines.push("});");
  lines.push("");
  lines.push("console.log(response.status, response.data);");
  return lines.join("\n");
}

function generatePythonRequests(req: HttpRequestInput): string {
  const url = buildFullUrl(req);
  const headers = buildEffectiveHeaders(req);
  const bodyStr = getBodyString(req);

  const lines: string[] = ["import requests", ""];
  lines.push(`url = "${escapeDouble(url)}"`);
  if (headers.length > 0) {
    lines.push("headers = {");
    for (const h of headers) {
      lines.push(`    "${escapeDouble(h.key)}": "${escapeDouble(h.value)}",`);
    }
    lines.push("}");
  }

  const args = [`"${req.method}"`, "url"];
  if (headers.length > 0) args.push("headers=headers");
  if (req.body.type === "json" && bodyStr) {
    lines.push(`payload = ${bodyStr.trim()}`);
    args.push("json=payload");
  } else if (bodyStr !== null) {
    lines.push(`payload = "${escapeDouble(bodyStr)}"`);
    args.push("data=payload");
  }

  lines.push("");
  lines.push(`response = requests.request(${args.join(", ")})`);
  lines.push("print(response.status_code, response.text)");
  return lines.join("\n");
}

function generateRustReqwest(req: HttpRequestInput): string {
  const url = buildFullUrl(req);
  const headers = buildEffectiveHeaders(req);
  const bodyStr = getBodyString(req);
  const methodFn = req.method.toLowerCase();

  const lines: string[] = [
    "use reqwest::Client;",
    "",
    "#[tokio::main]",
    "async fn main() -> Result<(), Box<dyn std::error::Error>> {",
    "    let client = Client::new();",
    `    let res = client`,
    `        .${methodFn}("${escapeDouble(url)}")`,
  ];
  for (const h of headers) {
    lines.push(`        .header("${escapeDouble(h.key)}", "${escapeDouble(h.value)}")`);
  }
  if (bodyStr !== null) {
    lines.push(`        .body(r#"${bodyStr}"#)`);
  }
  lines.push("        .send()");
  lines.push("        .await?;");
  lines.push("");
  lines.push('    println!("Status: {}", res.status());');
  lines.push('    println!("{}", res.text().await?);');
  lines.push("    Ok(())");
  lines.push("}");
  return lines.join("\n");
}

function generateGoHttp(req: HttpRequestInput): string {
  const url = buildFullUrl(req);
  const headers = buildEffectiveHeaders(req);
  const bodyStr = getBodyString(req);

  const lines: string[] = [
    "package main",
    "",
    "import (",
    '    "fmt"',
    '    "io"',
    '    "net/http"',
    ...(bodyStr !== null ? ['    "strings"'] : []),
    ")",
    "",
    "func main() {",
  ];
  if (bodyStr !== null) {
    lines.push(`    payload := strings.NewReader("${escapeDouble(bodyStr)}")`);
    lines.push(`    req, _ := http.NewRequest("${req.method}", "${escapeDouble(url)}", payload)`);
  } else {
    lines.push(`    req, _ := http.NewRequest("${req.method}", "${escapeDouble(url)}", nil)`);
  }
  for (const h of headers) {
    lines.push(`    req.Header.Add("${escapeDouble(h.key)}", "${escapeDouble(h.value)}")`);
  }
  lines.push("    res, err := http.DefaultClient.Do(req)");
  lines.push("    if err != nil { panic(err) }");
  lines.push("    defer res.Body.Close()");
  lines.push("    body, _ := io.ReadAll(res.Body)");
  lines.push('    fmt.Println(res.StatusCode, string(body))');
  lines.push("}");
  return lines.join("\n");
}

function generateCsharpHttp(req: HttpRequestInput): string {
  const url = buildFullUrl(req);
  const headers = buildEffectiveHeaders(req);
  const bodyStr = getBodyString(req);
  const ct =
    headers.find((h) => h.key.toLowerCase() === "content-type")?.value ?? "application/json";

  const lines: string[] = [
    "using System.Net.Http;",
    "using System.Text;",
    "",
    "using var client = new HttpClient();",
    `using var request = new HttpRequestMessage(new HttpMethod("${req.method}"), "${escapeDouble(url)}");`,
  ];
  for (const h of headers) {
    if (h.key.toLowerCase() === "content-type") continue;
    lines.push(`request.Headers.TryAddWithoutValidation("${escapeDouble(h.key)}", "${escapeDouble(h.value)}");`);
  }
  if (bodyStr !== null) {
    lines.push(`request.Content = new StringContent("${escapeDouble(bodyStr)}", Encoding.UTF8, "${escapeDouble(ct)}");`);
  }
  lines.push("using var response = await client.SendAsync(request);");
  lines.push("var body = await response.Content.ReadAsStringAsync();");
  lines.push('Console.WriteLine($"{(int)response.StatusCode} {body}");');
  return lines.join("\n");
}

export function generateCodeSnippet(req: HttpRequestInput, language: CodeLanguage): string {
  switch (language) {
    case "curl":
      return buildCurlCommand(req);
    case "js-fetch":
      return generateJsFetch(req);
    case "ts-axios":
      return generateTsAxios(req);
    case "python-requests":
      return generatePythonRequests(req);
    case "rust-reqwest":
      return generateRustReqwest(req);
    case "go-http":
      return generateGoHttp(req);
    case "csharp-http":
      return generateCsharpHttp(req);
  }
}
