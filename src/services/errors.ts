/**
 * Normalizes a thrown value into a message for the UI: an Error, a plain string,
 * or the `{ code, message }` object (`AppErrorDto`) a failed command rejects with.
 */
export function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  if (error && typeof error === "object" && "message" in error) return String(error.message);
  return "An unexpected error occurred.";
}
