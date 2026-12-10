import createClient from "openapi-typesafe-fetch";
import type { paths } from "./api.generated";

export const api = createClient<paths>({ baseUrl: window.location.origin });
