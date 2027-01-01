-- No wait before an auction house bid's result: what atom0s' InstantAH does for Ashita, on this client's own switch.
local function update()
  client.set_option("ah_result_delay", not settings.get("on"))
end

update()
events.on("settings_changed", update)
