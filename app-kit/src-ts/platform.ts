import { invoke } from "@tauri-apps/api/core"

/**
 * Whether the AI features are available on this machine (macOS only for now). Don't mount the
 * agent panel or the AI tools when it resolves to false. Needs `app_kit_platform_ai_available`
 * registered in `generate_handler!`.
 */
export function aiAvailable(): Promise<boolean> {
  return invoke<boolean>("app_kit_platform_ai_available")
}
